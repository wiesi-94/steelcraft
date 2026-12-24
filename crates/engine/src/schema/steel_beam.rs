//! Contract for the steel beam command, `frame.beam`.

use schemars::JsonSchema;
use serde::Deserialize;
use solidcraft_doc::steel_beam::{AtDepth, OnPlane, Turn};

use super::edit::FeatureRef;
use super::frame::ProfileParam;
use super::types::{GeoRefParam, SketchRef};
use super::{AngleExpr, FeatureCommon, LengthExpr, PointExpr3, feature_common, present};

/// Which side of the line the section is on, seen along the beam.
#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlaneSide {
    #[default]
    Middle,
    Left,
    Right,
}

impl From<PlaneSide> for OnPlane {
    fn from(side: PlaneSide) -> Self {
        match side {
            PlaneSide::Middle => OnPlane::Middle,
            PlaneSide::Left => OnPlane::Left,
            PlaneSide::Right => OnPlane::Right,
        }
    }
}

/// Quarter turns of the section about the beam: `top` keeps the web upright; `front`, `below`
/// and `back` turn it by 90, 180 and 270 degrees.
#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SectionTurn {
    Front,
    #[default]
    Top,
    Back,
    Below,
}

impl From<SectionTurn> for Turn {
    fn from(turn: SectionTurn) -> Self {
        match turn {
            SectionTurn::Front => Turn::Front,
            SectionTurn::Top => Turn::Top,
            SectionTurn::Back => Turn::Back,
            SectionTurn::Below => Turn::Below,
        }
    }
}

/// Where the section is in height: centred on the line, above it or below it.
#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DepthSide {
    Middle,
    Front,
    #[default]
    Behind,
}

impl From<DepthSide> for AtDepth {
    fn from(side: DepthSide) -> Self {
        match side {
            DepthSide::Middle => AtDepth::Middle,
            DepthSide::Front => AtDepth::Front,
            DepthSide::Behind => AtDepth::Behind,
        }
    }
}

/// What a point of the beam is attached to and follows: `point`, or where the two of `crossing`
/// cross.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum AttachParam {
    /// A sketch point, a corner of a body, a construction point or the origin.
    Point(GeoRefParam),
    /// Two straight sketch lines or edges.
    Crossing([GeoRefParam; 2]),
    /// Where two lines of an axis grid cross on one of its levels.
    Grid(GridPointParam),
}

/// A crossing of an axis grid, by its lines' labels.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridPointParam {
    /// The Axis Grid feature, by id or name.
    pub grid: FeatureRef,
    /// The label of the line across x.
    pub x: String,
    /// The label of the line across y.
    pub y: String,
    /// The label of the level.
    pub z: String,
}

/// The sketch lines and arcs a beam runs along as one piece.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AlongParam {
    /// The sketch, by id or name.
    pub sketch: SketchRef,
    /// The lines and arcs by id, in order along the beam; each runs on smoothly from the last.
    #[schemars(length(min = 1, max = 1000))]
    pub curves: Vec<String>,
    /// True: the beam starts where the curves end.
    #[serde(default)]
    pub reversed: bool,
}

/// Create a steel beam between two points, or along sketch lines and arcs. The beam runs along its own x from start to end; its
/// y is to the left and its z up.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct BeamParams {
    /// The start point. Needed unless `start_at` or `along` gives it.
    #[serde(default)]
    pub start: Option<PointExpr3>,
    /// The end point. Needed unless `end_at` or `along` gives it.
    #[serde(default)]
    pub end: Option<PointExpr3>,
    /// Attaches the start to the model: it follows what it is attached to.
    #[serde(default)]
    pub start_at: Option<AttachParam>,
    /// Attaches the end to the model.
    #[serde(default)]
    pub end_at: Option<AttachParam>,
    /// Runs the beam along sketch lines and arcs, which give both its points.
    #[serde(default)]
    pub along: Option<AlongParam>,
    /// The beam's own name, which its body is named after. Default: BEAM. (`name` is the feature's.)
    #[serde(default)]
    pub beam_name: Option<String>,
    /// The section: a standard size by name, or a built-in profile with its dimensions.
    pub profile: ProfileParam,
    /// The steel grade, a material by name; "" for none. Default: S235JR.
    #[serde(default)]
    pub material: Option<String>,
    /// The surface treatment, any text. Default: none.
    #[serde(default)]
    pub finish: Option<String>,
    /// The class, 0 to 14, which gives the beam its colour. Default: 3.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "u32", range(min = 0, max = 14))]
    pub class: Option<u32>,
    /// What the part's marks start with. Default: w.
    #[serde(default)]
    pub part_prefix: Option<String>,
    /// The first number of the part's series. Default: 1.
    #[serde(default)]
    pub part_start: Option<u32>,
    /// What the assembly's marks start with. Default: B.
    #[serde(default)]
    pub assembly_prefix: Option<String>,
    /// The first number of the assembly's series. Default: 1.
    #[serde(default)]
    pub assembly_start: Option<u32>,
    /// Which side of the line the section is on. Default: middle.
    #[serde(default)]
    pub plane: PlaneSide,
    /// Moves the section further that way; from the middle, to the left. Default: 0 mm.
    #[serde(default)]
    pub plane_offset: Option<LengthExpr>,
    /// Quarter turns of the section. Default: top.
    #[serde(default)]
    pub rotation: SectionTurn,
    /// A further turn, counter-clockwise seen looking back from the end. Default: 0 degrees.
    #[serde(default)]
    pub rotation_angle: Option<AngleExpr>,
    /// Where the section is in height. Default: behind (below the line).
    #[serde(default)]
    pub depth: DepthSide,
    /// Moves the section further that way; from the middle, up. Default: 0 mm.
    #[serde(default)]
    pub depth_offset: Option<LengthExpr>,
    /// How far the start is moved along the beam's x, y and z. Default: 0 mm each.
    #[serde(default)]
    pub start_offset: Option<PointExpr3>,
    /// How far the end is moved along the beam's x, y and z. Default: 0 mm each.
    #[serde(default)]
    pub end_offset: Option<PointExpr3>,
    #[serde(flatten, deserialize_with = "feature_common")]
    pub common: FeatureCommon,
}
