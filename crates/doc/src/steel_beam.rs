//! Steel beams: one straight member between two points of its own, with what a workshop needs to
//! know about it. The points are coordinates, not references, so a beam stands by itself and
//! either end can be dragged.
//!
//! The beam runs along x from its start to its end; y is to its left and z up ([`member_axes`]).
//! [`Position`] says how its section lies about the line between the points, and the end offsets
//! move the ends along these axes while the points stay where they are.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use cad_geom::bar_placement::{Lie, moved_end, section_shift};
use cad_values::{Plane, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use solidcraft_geom::prelude::*;

use crate::expr::{Kind, Value};
use crate::frame::{ProfileSpec, UpAxis, member_axes, placed, profile_bounds};
use crate::{DocError, Expr, Feature, ModelState, PointExpr, Result};

/// The shortest beam, mm.
const MIN_LENGTH: f64 = 1e-3;
/// The longest an offset or a beam may be, mm.
const MAX_LENGTH: f64 = 1e6;
/// The longest name, prefix, grade or finish, in characters.
pub const MAX_TEXT: usize = 128;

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
        Ok(())
    }
}

/// Adds the beam's body: its section, turned and laid beside the line as its position says,
/// swept from its moved start to its moved end.
pub(crate) fn evaluate(beam: &Beam, vals: &BTreeMap<String, Value>, f: &Feature, st: &mut ModelState) -> Result<()> {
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
    let (start, end) = (crate::eval::point(vals, &beam.start)?, crate::eval::point(vals, &beam.end)?);
    let line = end - start;
    if line.len() < MIN_LENGTH {
        return Err(invalid("the beam's start and end points are the same"));
    }
    let up_axis = UpAxis::default();
    let axes = |d: Vec3| {
        let (left, up) = member_axes(d, 0.0, up_axis)?;
        Some([d.normalized()?, left, up])
    };
    let frame = axes(line).ok_or_else(|| invalid("the beam has no direction"))?;
    let (from, to) = (moved_end(start, frame, offset(&beam.start_offset)?), moved_end(end, frame, offset(&beam.end_offset)?));
    let run = to - from;
    if run.dot(line) <= 0.0 || run.len() < MIN_LENGTH {
        return Err(invalid("the end offsets leave no beam"));
    }
    if run.len() > MAX_LENGTH {
        return Err(invalid("a beam must be at most 1e6 mm long"));
    }
    let [_, left, up] = axes(run).ok_or_else(|| invalid("the beam has no direction"))?;
    let section = beam.profile.resolve(|_, e, kind| crate::eval::val(vals, e, kind))?.region()?;
    let turned = placed(&section, Vec2::ZERO, Vec2::ZERO, beam.position.rotation.angle() + turn);
    let (low, high) = profile_bounds(std::slice::from_ref(&turned)).ok_or_else(|| invalid("the beam's profile is empty"))?;
    let position = &beam.position;
    let by = section_shift(low, high, (position.plane.lie(), length(&position.plane_offset)?), (position.depth.lie(), length(&position.depth_offset)?));
    let region = placed(&turned, Vec2::ZERO, by, 0.0);
    let plane = Plane::new(from, left, up).ok_or_else(|| invalid("the beam's section plane is degenerate"))?;
    let mut bodies = solidcraft_kernel::extrude(&plane, &[region], 0.0, run.len())?;
    let body = bodies.pop().filter(|_| bodies.is_empty()).ok_or_else(|| invalid("a beam must be one solid"))?;
    let name = if f.body_names.first().is_some_and(|n| !n.is_empty()) {
        crate::eval::new_name(st, f, 0)
    } else {
        crate::eval::unique_body_name(st, &beam.name)
    };
    st.bodies.push(crate::ModelBody::traced_new(name, crate::lineage::numbered_tool(body), f.id));
    Ok(())
}
