//! `frame.beam`: one steel beam between two points of its own, attached to the model, or along
//! sketch curves.

use serde_json::Value;
use solidcraft_doc::FeatureKind;
use solidcraft_doc::steel_beam::{Along, Attach, Beam, Position, Series};

use crate::params::bad;
use crate::schema::steel_beam::{AttachParam, BeamParams};
use crate::{Result, Session};

/// The grade a beam is made of unless another is given.
pub const DEFAULT_GRADE: &str = "S235JR";
/// The class a beam has unless another is given.
pub const DEFAULT_CLASS: u32 = 3;

/// What a point is attached to, its picks named on the model as it is now.
fn attach(s: &Session, at: Option<AttachParam>, cmd: &str, what: &str) -> Result<Option<Attach>> {
    let pick = |r: &crate::schema::types::GeoRefParam| super::super::construct::pick_ref(s, Some(&r.0), cmd, what);
    Ok(match at {
        None => None,
        Some(AttachParam::Point(at)) => Some(Attach::Point { at: pick(&at)? }),
        Some(AttachParam::Grid(at)) => {
            let grid = super::super::edit::feature_id(s, Some(&at.grid.0), cmd)?;
            if !s.doc.feature(grid).is_some_and(|f| matches!(f.kind, FeatureKind::AxisGrid { .. })) {
                return Err(bad(cmd, format!("`{what}`: that feature is no axis grid")));
            }
            Some(Attach::Grid { grid: solidcraft_doc::FeatureId(grid), x: at.x, y: at.y, z: at.z })
        }
        Some(AttachParam::Crossing([a, b])) => Some(Attach::Crossing { a: pick(&a)?, b: pick(&b)? }),
    })
}

pub(super) fn beam(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "frame.beam";
    let args: BeamParams = crate::schema::read(cmd, p)?;
    let text = |v: Option<String>, default: &str| v.map_or_else(|| default.to_string(), |t| t.trim().to_string());
    let mut material = text(args.material, DEFAULT_GRADE);
    if !material.is_empty() {
        material = s
            .doc
            .material_name(&material)
            .filter(|name| s.doc.material_density(name).is_some())
            .ok_or_else(|| bad(cmd, format!("no material `{material}` in this design")))?
            .to_string();
    }
    let zero = || ["0 mm".into(), "0 mm".into(), "0 mm".into()];
    let start_at = attach(s, args.start_at, cmd, "start_at")?;
    let end_at = attach(s, args.end_at, cmd, "end_at")?;
    let along = match args.along {
        None => None,
        Some(along) => {
            let sketch = super::super::features::sketch_id(s, Some(&Value::String(along.sketch.0)), cmd, "along.sketch")?;
            Some(Along { sketch: solidcraft_doc::SketchId(sketch), curves: along.curves, reversed: along.reversed })
        }
    };
    let point = |given: Option<crate::schema::PointExpr3>, elsewhere: bool, what: &str| match given {
        Some(p) => Ok(p.0),
        None if elsewhere => Ok(zero()),
        None => Err(bad(cmd, format!("`{what}` is required unless `{what}_at` or `along` gives it"))),
    };
    let beam = Beam {
        start: point(args.start, start_at.is_some() || along.is_some(), "start")?,
        end: point(args.end, end_at.is_some() || along.is_some(), "end")?,
        name: text(args.beam_name, "BEAM"),
        profile: args.profile.0,
        material,
        finish: text(args.finish, ""),
        class: args.class.unwrap_or(DEFAULT_CLASS),
        part: Series { prefix: text(args.part_prefix, "w"), start: args.part_start.unwrap_or(1) },
        assembly: Series { prefix: text(args.assembly_prefix, "B"), start: args.assembly_start.unwrap_or(1) },
        position: Position {
            plane: args.plane.into(),
            plane_offset: args.plane_offset.map_or_else(|| "0 mm".into(), |v| v.0),
            rotation: args.rotation.into(),
            rotation_angle: args.rotation_angle.map_or_else(|| "0 deg".into(), |v| v.0),
            depth: args.depth.into(),
            depth_offset: args.depth_offset.map_or_else(|| "0 mm".into(), |v| v.0),
        },
        start_offset: args.start_offset.map_or_else(zero, |v| v.0),
        end_offset: args.end_offset.map_or_else(zero, |v| v.0),
        start_at,
        end_at,
        along,
    };
    beam.check().map_err(|e| bad(cmd, e.to_string()))?;
    let kind = FeatureKind::SteelBeam { beam: Box::new(beam) };
    for (label, expression, kind) in kind.inputs() {
        super::super::features::check_expr(s, &expression, kind, cmd, label)?;
    }
    super::super::features::add_feature(s, p, kind)
}
