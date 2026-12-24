//! Steel beams: one member between two points of its own, with what a workshop needs to know
//! about it. The points are coordinates, so a beam stands by itself and either end can be
//! dragged; a point can instead be attached to the model ([`Beam::start_at`]), and the whole beam
//! can run along sketch lines and arcs ([`Along`]). Either then follows what it is attached to,
//! and says so when that is gone rather than staying where it last was.
//!
//! The beam runs along x from its start to its end; y is to its left and z up ([`member_axes`]).
//! [`Position`] says how its section lies about the line between the points, and the end offsets
//! move the ends along these axes while the points stay where they are.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use cad_geom::bar_placement::{Lie, moved_end, path_end_moved, path_length, path_start_moved, run_direction, section_shift};
use cad_values::{Plane, Region2, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use solidcraft_feature_frames::frame_data::{PieceData, Segment};
use solidcraft_feature_frames::frames_api::{PathFailure, PathRefusal};
use solidcraft_geom::prelude::*;
use solidcraft_kernel::{Body, PathSeg};
use solidcraft_sketch::CurveKind;

use crate::construct::{GeoRef, PointDef};
use crate::expr::{Kind, Value};
use crate::frame::{ProfileSpec, UpAxis, member_axes, placed, profile_bounds};
use crate::{DocError, Document, Expr, Feature, FeatureId, FeatureKind, ModelState, PointExpr, Result, SketchId};

/// The shortest beam, mm.
const MIN_LENGTH: f64 = 1e-3;
/// The longest an offset or a beam may be, mm.
const MAX_LENGTH: f64 = 1e6;
/// How far apart two offsets given as the same may be, mm.
const SAME: f64 = 1e-9;
/// The longest name, prefix, grade or finish, in characters.
pub const MAX_TEXT: usize = 128;

/// The most curves one beam runs along.
pub const MAX_CURVES: usize = 1000;

/// The colour each class is shown in, by its number.
pub const CLASS_COLORS: &[[u8; 3]] = &[
    [0, 0, 0],
    [157, 157, 169],
    [231, 83, 92],
    [91, 151, 35],
    [30, 67, 131],
    [33, 202, 156],
    [255, 229, 0],
    [146, 56, 177],
    [181, 103, 51],
    [192, 41, 141],
    [174, 199, 102],
    [12, 138, 207],
    [175, 129, 192],
    [244, 177, 0],
    [61, 0, 163],
];

/// The colours the two points are shown in: the start's and the end's.
pub const POINT_COLORS: [[u8; 3]; 2] = [[255, 229, 0], [255, 105, 180]];

/// Which side of the line the section is on, seen from above along the beam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnPlane {
    /// Centred; a positive offset moves it left.
    #[default]
    Middle,
    Left,
    Right,
}

impl OnPlane {
    pub const ALL: [OnPlane; 3] = [OnPlane::Middle, OnPlane::Right, OnPlane::Left];

    fn lie(self) -> Lie {
        match self {
            OnPlane::Middle => Lie::Centred,
            OnPlane::Left => Lie::Positive,
            OnPlane::Right => Lie::Negative,
        }
    }
}

/// Which way the top of the section faces, in quarter turns about the beam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    Front,
    /// The section as it is drawn, its web upright.
    #[default]
    Top,
    Back,
    Below,
}

impl Turn {
    pub const ALL: [Turn; 4] = [Turn::Front, Turn::Top, Turn::Back, Turn::Below];

    fn angle(self) -> f64 {
        match self {
            Turn::Top => 0.0,
            Turn::Front => FRAC_PI_2,
            Turn::Below => 2.0 * FRAC_PI_2,
            Turn::Back => 3.0 * FRAC_PI_2,
        }
    }
}

/// Whether the section is above or below the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtDepth {
    /// Centred; a positive offset moves it up.
    Middle,
    /// Above the line.
    Front,
    /// Below the line, its top on it.
    #[default]
    Behind,
}

impl AtDepth {
    pub const ALL: [AtDepth; 3] = [AtDepth::Middle, AtDepth::Front, AtDepth::Behind];

    fn lie(self) -> Lie {
        match self {
            AtDepth::Middle => Lie::Centred,
            AtDepth::Front => Lie::Positive,
            AtDepth::Behind => Lie::Negative,
        }
    }
}

impl crate::walk::Walk for OnPlane {}
impl crate::walk::Walk for Turn {}
impl crate::walk::Walk for AtDepth {}

/// How the section lies about the line between the points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, solidcraft_derive::Walk)]
#[serde(deny_unknown_fields)]
pub struct Position {
    #[serde(default)]
    pub plane: OnPlane,
    #[walk(length = "On Plane")]
    pub plane_offset: Expr,
    #[serde(default)]
    pub rotation: Turn,
    #[walk(angle = "Rotation")]
    pub rotation_angle: Expr,
    #[serde(default)]
    pub depth: AtDepth,
    #[walk(length = "At Depth")]
    pub depth_offset: Expr,
}

impl Default for Position {
    fn default() -> Self {
        Position {
            plane: OnPlane::default(),
            plane_offset: "0 mm".into(),
            rotation: Turn::default(),
            rotation_angle: "0 deg".into(),
            depth: AtDepth::default(),
            depth_offset: "0 mm".into(),
        }
    }
}

/// A numbering series: the letters its marks start with and its first number. Kept for the
/// numbering; nothing is numbered yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, solidcraft_derive::Walk)]
#[serde(deny_unknown_fields)]
pub struct Series {
    pub prefix: String,
    pub start: u32,
}

/// What a point of a beam is attached to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, solidcraft_derive::Walk)]
#[serde(tag = "to", rename_all = "snake_case", deny_unknown_fields)]
pub enum Attach {
    /// A sketch point, a corner of a body, a construction point or the origin.
    Point { at: GeoRef },
    /// Where two straight sketch lines or edges cross.
    Crossing { a: GeoRef, b: GeoRef },
    /// Where the lines of an axis grid called `x` and `y` cross on the level called `z`.
    Grid { grid: FeatureId, x: String, y: String, z: String },
}

impl Attach {
    /// Where it is, in the frame of `component`.
    fn resolve(&self, doc: &Document, vals: &BTreeMap<String, Value>, component: u64, st: &ModelState) -> Result<Vec3> {
        let point = |def| crate::eval::attached_point(doc, vals, component, st, &def);
        match self {
            Attach::Point { at } => point(PointDef::At { point: at.clone() }),
            Attach::Crossing { a, b } => point(PointDef::TwoEdges { a: a.clone(), b: b.clone() }),
            Attach::Grid { grid, x, y, z } => crate::eval::attached_crossing(doc, vals, component, st, *grid, [x, y, z]),
        }
    }
}

/// Sketch lines and arcs a beam runs along as one piece, each running on tangentially from the
/// one before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, solidcraft_derive::Walk)]
#[serde(deny_unknown_fields)]
pub struct Along {
    pub sketch: SketchId,
    /// The curves by id, in order along the beam.
    pub curves: Vec<String>,
    /// The beam starts where the curves end.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
}

/// A steel beam as its feature saves it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, solidcraft_derive::Walk)]
#[serde(deny_unknown_fields)]
pub struct Beam {
    #[serde(with = "crate::document::point_expr")]
    #[walk(placement)]
    pub start: PointExpr,
    #[serde(with = "crate::document::point_expr")]
    #[walk(placement)]
    pub end: PointExpr,
    pub name: String,
    pub profile: ProfileSpec,
    /// The steel grade, a material by name; empty: none.
    pub material: String,
    /// The surface treatment, in the user's own words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub finish: String,
    /// The class, an index into [`CLASS_COLORS`].
    pub class: u32,
    pub part: Series,
    pub assembly: Series,
    pub position: Position,
    /// How far each end is moved along the beam's x, y and z.
    #[walk(length = ["Start Dx", "Start Dy", "Start Dz"])]
    pub start_offset: [Expr; 3],
    #[walk(length = ["End Dx", "End Dy", "End Dz"])]
    pub end_offset: [Expr; 3],
    /// What the start is attached to; `start` is then where it was when it was attached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_at: Option<Attach>,
    /// What the end is attached to, as `start_at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_at: Option<Attach>,
    /// The curves the beam runs along, which then give both its points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<Along>,
}

fn invalid(message: impl Into<String>) -> DocError {
    DocError::Invalid(message.into())
}

impl Beam {
    /// The grade assigned to the beam; `None` when it has none.
    pub(crate) fn grade(&self) -> Option<&str> {
        Some(self.material.as_str()).filter(|m| !m.trim().is_empty())
    }

    /// The colour of the beam's class. A damaged file's class shows as class 1.
    pub(crate) fn class_look(&self) -> crate::appearance::Look {
        let class = usize::try_from(self.class).ok().filter(|c| *c < CLASS_COLORS.len()).unwrap_or(1);
        let color = CLASS_COLORS.get(class).copied().unwrap_or([157, 157, 169]);
        crate::appearance::Look { name: format!("Class {class}"), color, opacity: 1.0, origin: None, pbr: None }
    }

    /// Whether the beam takes any of its points from the model.
    pub fn attached(&self) -> bool {
        self.start_at.is_some() || self.end_at.is_some() || self.along.is_some()
    }

    /// Refuses texts, a class or numbers no beam can have.
    pub fn check(&self) -> Result<()> {
        for (what, text) in [
            ("name", &self.name),
            ("material", &self.material),
            ("finish", &self.finish),
            ("part prefix", &self.part.prefix),
            ("assembly prefix", &self.assembly.prefix),
        ] {
            if text.chars().count() > MAX_TEXT || text.chars().any(char::is_control) {
                return Err(invalid(format!("the beam's {what} must be at most {MAX_TEXT} characters, without control characters")));
            }
        }
        if self.name.trim().is_empty() {
            return Err(invalid("the beam needs a name"));
        }
        if usize::try_from(self.class).map_or(true, |c| c >= CLASS_COLORS.len()) {
            return Err(invalid(format!("the class must be 0 to {}", CLASS_COLORS.len() - 1)));
        }
        if let Some(along) = &self.along {
            if along.curves.is_empty() || along.curves.len() > MAX_CURVES {
                return Err(invalid(format!("a beam runs along 1 to {MAX_CURVES} curves")));
            }
            if self.start_at.is_some() || self.end_at.is_some() {
                return Err(invalid("a beam along curves takes both its points from them"));
            }
        }
        Ok(())
    }
}

/// Where a beam runs, in its component's frame.
enum Run {
    Straight {
        start: Vec3,
        end: Vec3,
    },
    /// Along more than one straight line.
    Path(Vec<PieceData>),
}

impl Run {
    fn ends(&self) -> Result<[Vec3; 2]> {
        match self {
            Run::Straight { start, end } => Ok([*start, *end]),
            Run::Path(pieces) => match (pieces.first(), pieces.last()) {
                (Some(first), Some(last)) => Ok([first.a, last.b]),
                _ => Err(invalid("the beam runs along no curve")),
            },
        }
    }
}

fn run_along(doc: &Document, component: u64, st: &ModelState, along: &Along) -> Result<Run> {
    let pieces = crate::eval::frame_member::beam_path(doc, component, st, along)?;
    Ok(match pieces.as_slice() {
        [PieceData { a, b, segment: Segment::Line { .. }, .. }] => Run::Straight { start: *a, end: *b },
        _ => Run::Path(pieces),
    })
}

fn run(doc: &Document, vals: &BTreeMap<String, Value>, beam: &Beam, f: &Feature, st: &ModelState) -> Result<Run> {
    if let Some(along) = &beam.along {
        return run_along(doc, f.component, st, along);
    }
    let point = |at: &Option<Attach>, free: &PointExpr, which: &str| match at {
        Some(def) => def.resolve(doc, vals, f.component, st).map_err(|e| invalid(format!("what the beam's {which} is attached to is gone: {e}"))),
        None => crate::eval::point(vals, free),
    };
    Ok(Run::Straight { start: point(&beam.start_at, &beam.start, "start")?, end: point(&beam.end_at, &beam.end, "end")? })
}

/// Where the start and end of steel beam `f` are, in its component's frame, read from the state
/// `st` before it. An error when what one is attached to is gone.
pub fn ends(doc: &Document, f: &Feature, st: &ModelState) -> Result<[Vec3; 2]> {
    let FeatureKind::SteelBeam { beam } = &f.kind else { return Err(invalid("not a steel beam")) };
    run(doc, &doc.evaluation_values(), beam, f, st)?.ends()
}

/// Where a beam along `along` starts and ends, in the frame of `component`, and whether it is
/// straight.
pub fn along_ends(doc: &Document, st: &ModelState, component: u64, along: &Along) -> Result<([Vec3; 2], bool)> {
    let run = run_along(doc, component, st, along)?;
    Ok((run.ends()?, matches!(run, Run::Straight { .. })))
}

/// Where `to` is now in the frame of `component`, for a point about to be attached to it.
pub fn attached_at(doc: &Document, st: &ModelState, component: u64, to: &Attach) -> Result<Vec3> {
    to.resolve(doc, &doc.evaluation_values(), component, st)
}

/// The sketch and its points the start and end of a beam along curves are at, by id: what to move
/// to move that end. None at an end the sketch has no point of its own for (a drawn 3D line).
pub fn sketch_ends(f: &Feature, st: &ModelState) -> Option<(u64, [Option<String>; 2])> {
    let FeatureKind::SteelBeam { beam } = &f.kind else { return None };
    let along = beam.along.as_ref()?;
    let sketch = &st.sketch(along.sketch.0)?.sketch;
    let points = |id: &String| {
        let curve = sketch.curves.get(sketch.curve_index(id)?)?;
        match curve.kind {
            CurveKind::Line { a, b } | CurveKind::Arc { a, b, .. } => Some([a, b]),
            _ => None,
        }
    };
    let ends: Vec<Option<[usize; 2]>> = along.curves.iter().map(points).collect();
    // Of the two points of an outer curve, the one its neighbour does not run on from.
    let free = |own: Option<[usize; 2]>, next: Option<[usize; 2]>, last: bool| {
        let [a, b] = own?;
        let at = |i: usize| sketch.point(i);
        let shared = |i: usize| next.is_some_and(|n| n.iter().any(|j| *j == i || (at(i).is_some() && at(i) == at(*j))));
        let end = match (shared(a), shared(b)) {
            (true, false) => b,
            (false, true) => a,
            _ if last => b,
            _ => a,
        };
        sketch.points.get(end).map(|p| p.id.clone())
    };
    let n = ends.len();
    let (first, last) = (ends.first().copied()?, ends.last().copied()?);
    let mut out =
        [free(first, ends.get(1).copied().flatten(), false), free(last, n.checked_sub(2).and_then(|i| ends.get(i).copied()).flatten(), true)];
    if along.reversed {
        out.reverse();
    }
    Some((along.sketch.0, out))
}

/// Adds the beam's body: its section, turned and laid beside the line as its position says,
/// swept from its moved start to its moved end.
pub(crate) fn evaluate(doc: &Document, vals: &BTreeMap<String, Value>, beam: &Beam, f: &Feature, st: &mut ModelState) -> Result<()> {
    beam.check()?;
    let length = |e: &Expr| {
        let v = crate::eval::val(vals, e, Kind::Length)?;
        if v.is_finite() && v.abs() <= MAX_LENGTH { Ok(v) } else { Err(invalid("a beam's offsets must be at most 1e6 mm")) }
    };
    let turn = crate::eval::val(vals, &beam.position.rotation_angle, Kind::Angle)?;
    if !turn.is_finite() || turn.abs() > 1e6 {
        return Err(invalid("the beam's rotation must be finite and at most 1e6 radians"));
    }
    let offset = |[x, y, z]: &[Expr; 3]| Ok::<_, DocError>(Vec3::new(length(x)?, length(y)?, length(z)?));
    let (start_by, end_by) = (offset(&beam.start_offset)?, offset(&beam.end_offset)?);
    let section = beam.profile.resolve(|_, e, kind| crate::eval::val(vals, e, kind))?.region()?;
    let turned = placed(&section, Vec2::ZERO, Vec2::ZERO, beam.position.rotation.angle() + turn);
    let (low, high) = profile_bounds(std::slice::from_ref(&turned)).ok_or_else(|| invalid("the beam's profile is empty"))?;
    let position = &beam.position;
    let by =
        section_shift(low, high, (position.plane.lie(), length(&position.plane_offset)?), (position.depth.lie(), length(&position.depth_offset)?));
    let body = match run(doc, vals, beam, f, st)? {
        Run::Straight { start, end } => straight(start, end, start_by, end_by, placed(&turned, Vec2::ZERO, by, 0.0))?,
        Run::Path(pieces) => {
            // Moving one end of a curve aside would bend it otherwise than drawn.
            if (start_by.y - end_by.y).abs() > SAME || (start_by.z - end_by.z).abs() > SAME {
                return Err(invalid("a curved beam can only be moved aside as a whole: give both ends the same Dy and Dz"));
            }
            let aside = by + Vec2::new(start_by.y, start_by.z);
            curved(&pieces, start_by.x, end_by.x, &placed(&turned, Vec2::ZERO, aside, 0.0))?
        }
    };
    let name = if f.body_names.first().is_some_and(|n| !n.is_empty()) {
        crate::eval::new_name(st, f, 0)
    } else {
        crate::eval::unique_body_name(st, &beam.name)
    };
    st.bodies.push(crate::ModelBody::traced_new(name, crate::lineage::numbered_tool(body), f.id));
    Ok(())
}

/// The beam's own axes where it runs `along`: that way, to its left and up.
fn axes(along: Vec3) -> Result<[Vec3; 3]> {
    let (left, up) = member_axes(along, 0.0, UpAxis::default()).ok_or_else(|| invalid("the beam has no direction"))?;
    Ok([along, left, up])
}

fn straight(start: Vec3, end: Vec3, start_by: Vec3, end_by: Vec3, region: Region2) -> Result<Body> {
    let line = end - start;
    let along = run_direction(line, line, MIN_LENGTH).ok_or_else(|| invalid("the beam's start and end points are the same"))?;
    let frame = axes(along)?;
    let (from, to) = (moved_end(start, frame, start_by), moved_end(end, frame, end_by));
    let run = to - from;
    let along = run_direction(line, run, MIN_LENGTH).ok_or_else(|| invalid("the end offsets leave no beam"))?;
    if run.len() > MAX_LENGTH {
        return Err(invalid("a beam must be at most 1e6 mm long"));
    }
    let [_, left, up] = axes(along)?;
    let plane = Plane::new(from, left, up).ok_or_else(|| invalid("the beam's section plane is degenerate"))?;
    let mut bodies = solidcraft_kernel::extrude(&plane, &[region], 0.0, run.len())?;
    bodies.pop().filter(|_| bodies.is_empty()).ok_or_else(|| invalid("a beam must be one solid"))
}

/// The beam bent along `pieces`, its start moved `start_by` along them and its end `end_by`.
fn curved(pieces: &[PieceData], start_by: f64, end_by: f64, region: &Region2) -> Result<Body> {
    let first = pieces.first().ok_or_else(|| invalid("the beam runs along no curve"))?;
    solidcraft_feature_frames::frames_route::check_bend_clearance(pieces, region, Vec2::ZERO, 0.0).map_err(|e| match e {
        PathFailure::Refused { why: PathRefusal::Bend(_), .. } => invalid("the beam's bend is too tight for its profile"),
        e => invalid(e.to_string()),
    })?;
    let path: Vec<PathSeg> = pieces.iter().map(crate::eval::frame_member::path_span).collect();
    let [_, left, up] = axes(first.t0)?;
    let nothing = || invalid("the end offsets leave no beam");
    let path = path_end_moved(&path, end_by, MIN_LENGTH).ok_or_else(nothing)?;
    let (path, [left, up]) = path_start_moved(&path, [left, up], start_by, MIN_LENGTH).ok_or_else(nothing)?;
    if path_length(&path).is_none_or(|l| l > MAX_LENGTH) {
        return Err(invalid("a beam must be at most 1e6 mm long"));
    }
    let from = path.first().ok_or_else(nothing)?.start();
    let plane = Plane::new(from, left, up).ok_or_else(|| invalid("the beam's section plane is degenerate"))?;
    Ok(solidcraft_kernel::sweep(&plane, region, &path)?)
}
