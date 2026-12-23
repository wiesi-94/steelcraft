//! `frame.beam`: one steel beam between two points of its own.

use serde_json::Value;
use solidcraft_doc::FeatureKind;
use solidcraft_doc::steel_beam::{Beam, Position, Series};

use crate::params::bad;
use crate::schema::steel_beam::BeamParams;
use crate::{Result, Session};

/// The grade a beam is made of unless another is given.
pub const DEFAULT_GRADE: &str = "S235JR";
/// The class a beam has unless another is given.
pub const DEFAULT_CLASS: u32 = 3;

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
    let beam = Beam {
        start: args.start.0,
        end: args.end.0,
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
    };
    beam.check().map_err(|e| bad(cmd, e.to_string()))?;
    let kind = FeatureKind::SteelBeam { beam: Box::new(beam) };
    for (label, expression, kind) in kind.inputs() {
        super::super::features::check_expr(s, &expression, kind, cmd, label)?;
    }
    super::super::features::add_feature(s, p, kind)
}
