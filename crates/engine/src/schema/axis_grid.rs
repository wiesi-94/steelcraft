//! Contract for the axis grid command, `frame.grid`.

use schemars::JsonSchema;
use serde::Deserialize;

use super::{FeatureCommon, LengthExpr, PointExpr3, feature_common};

/// The grid lines across one axis.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridAxisParam {
    /// Where the lines are, in mm separated by spaces; `3*6000` is three times 6000. On x and y
    /// the first is measured from the origin and each other one from the line before; on z every
    /// one is a height from the origin.
    pub places: String,
    /// Their labels, separated by spaces. Lines without one count up: 1, 2… on x, A, B… on y; a
    /// level is called by its height.
    #[serde(default)]
    pub labels: Option<String>,
    /// How far the lines along this axis run on before its first place. Default: 2000 mm.
    #[serde(default)]
    pub before: Option<LengthExpr>,
    /// How far they run on past its last place. Default: 2000 mm.
    #[serde(default)]
    pub past: Option<LengthExpr>,
}

/// Create an axis grid: labelled lines at x and y places, on every level. Steel beams' points
/// attach to its crossings.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct GridParams {
    /// Where the grid is measured from. Default: the origin.
    #[serde(default)]
    pub origin: Option<PointExpr3>,
    /// The lines across x, which run along y.
    pub x: GridAxisParam,
    /// The lines across y, which run along x.
    pub y: GridAxisParam,
    /// The levels. Default: one at 0.
    #[serde(default)]
    pub z: Option<GridAxisParam>,
    /// The colour of the lines, `[r, g, b]`, 0 to 255 each.
    #[serde(default)]
    pub color: Option<[u8; 3]>,
    /// Whether points put on the grid in the view attach to it and follow it. Default: true.
    #[serde(default)]
    pub magnetic: Option<bool>,
    #[serde(flatten, deserialize_with = "feature_common")]
    pub common: FeatureCommon,
}
