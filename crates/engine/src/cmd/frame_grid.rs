//! `frame.grid`: the axis grid a building is laid out on.

use serde_json::Value;
use solidcraft_doc::FeatureKind;
use solidcraft_doc::axis_grid::{Axis, AxisGrid, DEFAULT_COLOR};

use crate::params::bad;
use crate::schema::axis_grid::{GridAxisParam, GridParams};
use crate::{Result, Session};

/// How far the lines run past the outer ones unless told, mm.
pub const DEFAULT_BEYOND: &str = "2000 mm";

fn axis(given: GridAxisParam) -> Axis {
    let beyond = |e: Option<crate::schema::LengthExpr>| e.map_or_else(|| DEFAULT_BEYOND.into(), |e| e.0);
    Axis {
        places: given.places.trim().to_string(),
        labels: given.labels.map(|l| l.trim().to_string()).unwrap_or_default(),
        beyond: [beyond(given.before), beyond(given.past)],
    }
}

pub(super) fn grid(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "frame.grid";
    let args: GridParams = crate::schema::read(cmd, p)?;
    let levels = args.z.unwrap_or_else(|| GridAxisParam { places: "0".into(), labels: None, before: None, past: None });
    let grid = AxisGrid {
        origin: args.origin.map_or_else(|| ["0 mm".into(), "0 mm".into(), "0 mm".into()], |v| v.0),
        x: axis(args.x),
        y: axis(args.y),
        z: axis(levels),
        color: args.color.unwrap_or(DEFAULT_COLOR),
        magnetic: args.magnetic.unwrap_or(true),
    };
    let kind = FeatureKind::AxisGrid { grid: Box::new(grid) };
    for (label, expression, kind) in kind.inputs() {
        super::super::features::check_expr(s, &expression, kind, cmd, label)?;
    }
    if let FeatureKind::AxisGrid { grid } = &kind {
        grid.layout(&s.doc.evaluation_values()).map_err(|e| bad(cmd, e.to_string()))?;
    }
    super::super::features::add_feature(s, p, kind)
}
