//! Axis grids: the named lines a building is laid out on. Lines at given x and y places cross on
//! every level; a steel beam's points attach to the crossings by the lines' labels
//! ([`crate::steel_beam::Attach::Grid`]).
//!
//! The grid is kept in the model as a plane through its origin ([`ConstructGeom::Plane`]), so it
//! is placed with its component as other construction geometry is, and a sketch can be put on it.

use std::collections::BTreeMap;

use cad_geom::axis_grid::GridLine;
use cad_values::{Plane, Vec3};
use serde::{Deserialize, Serialize};
use solidcraft_geom::prelude::*;

use crate::construct::{Construct, ConstructGeom};
use crate::expr::{Kind, Value};
use crate::{DocError, Document, Expr, Feature, FeatureId, FeatureKind, ModelState, PointExpr, Result};

/// The most lines across one axis, and the most levels.
pub const MAX_PLACES: usize = 200;
/// The most lines a whole grid draws.
const MAX_LINES: usize = 5000;
/// The farthest a line may be from the grid's origin, mm.
const MAX_LENGTH: f64 = 1e6;
/// The nearest two lines may be, mm.
const MIN_GAP: f64 = 1e-3;
/// The longest list of places or labels, in characters.
pub const MAX_TEXT: usize = 4000;
/// The colour a grid is drawn in unless another is given.
pub const DEFAULT_COLOR: [u8; 3] = [176, 80, 60];

/// The lines across one of the grid's axes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, solidcraft_derive::Walk)]
#[serde(deny_unknown_fields)]
pub struct Axis {
    /// Where they are, in mm separated by spaces, `3*6000` for three alike. On x and y the first
    /// is measured from the origin and each other one from the one before; on z all from the origin.
    pub places: String,
    /// What they are called, separated by spaces. Lines past the last label get one of their own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub labels: String,
    /// How far the lines along this axis run on before its first place and past its last.
    #[walk(length = ["Before", "Past"])]
    pub beyond: [Expr; 2],
}

/// An axis grid as its feature saves it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, solidcraft_derive::Walk)]
#[serde(deny_unknown_fields)]
pub struct AxisGrid {
    #[serde(with = "crate::document::point_expr")]
    #[walk(placement)]
    pub origin: PointExpr,
    pub x: Axis,
    pub y: Axis,
    /// The levels.
    pub z: Axis,
    pub color: [u8; 3],
    /// Points put on the grid attach to it and follow it.
    pub magnetic: bool,
}

/// A grid's places and labels, read from its texts.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub places: [Vec<f64>; 3],
    pub labels: [Vec<String>; 3],
    beyond: [[f64; 2]; 3],
}

/// A grid where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub plane: Plane,
    pub layout: Layout,
    pub color: [u8; 3],
    pub magnetic: bool,
}

fn invalid(message: impl Into<String>) -> DocError {
    DocError::Invalid(message.into())
}

fn read_places(axis: &Axis, name: &str, running: bool) -> Result<Vec<f64>> {
    if axis.places.chars().count() > MAX_TEXT {
        return Err(invalid(format!("the grid's {name} places must be at most {MAX_TEXT} characters")));
    }
    let number = |text: &str| {
        let v = text.parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() <= MAX_LENGTH);
        v.ok_or_else(|| {
            invalid(format!("the grid's {name} places: `{text}` is no length in mm of at most 1e6 (separate them by spaces, like `0 3*6000 4500`)"))
        })
    };
    let mut out: Vec<f64> = Vec::new();
    for token in axis.places.split_whitespace() {
        let (times, step) = match token.split_once('*') {
            Some((times, step)) => {
                let times = times.parse::<usize>().ok().filter(|n| (1..=MAX_PLACES).contains(n));
                (
                    times.ok_or_else(|| {
                        invalid(format!("the grid's {name} places: `{token}` needs a whole number from 1 to {MAX_PLACES} before the *"))
                    })?,
                    step,
                )
            }
            None => (1, token),
        };
        let step = number(step)?;
        for _ in 0..times {
            let at = match out.last() {
                Some(last) if running => last + step,
                _ => step,
            };
            if out.last().is_some_and(|last| at - last < MIN_GAP) {
                return Err(invalid(format!("the grid's {name} places: `{token}` does not come after the line before it")));
            }
            if out.len() >= MAX_PLACES || at.abs() > MAX_LENGTH {
                return Err(invalid(format!("a grid has at most {MAX_PLACES} lines across an axis, within 1e6 mm of its origin")));
            }
            out.push(at);
        }
    }
    if out.is_empty() {
        return Err(invalid(format!("the grid needs at least one {name} place")));
    }
    Ok(out)
}

/// 1, 2, 3 …
fn number(i: usize) -> String {
    (i + 1).to_string()
}

/// A, B … Z, AA, AB …
fn letters(mut i: usize) -> String {
    let mut out = String::new();
    loop {
        let letter = u8::try_from(i % 26).map_or('A', |n| char::from(b'A' + n));
        out.insert(0, letter);
        if i < 26 {
            return out;
        }
        i = i / 26 - 1;
    }
}

/// The height itself, signed.
fn height(z: f64) -> String {
    if z < 0.0 { format!("{z}") } else { format!("+{}", z.abs()) }
}

fn read_labels(axis: &Axis, name: &str, count: usize, own: impl Fn(usize) -> String) -> Result<Vec<String>> {
    if axis.labels.chars().count() > MAX_TEXT {
        return Err(invalid(format!("the grid's {name} labels must be at most {MAX_TEXT} characters")));
    }
    let given: Vec<&str> = axis.labels.split_whitespace().collect();
    let labels: Vec<String> = (0..count).map(|i| given.get(i).map_or_else(|| own(i), |l| l.to_string())).collect();
    let mut seen = std::collections::BTreeSet::new();
    match labels.iter().find(|l| !seen.insert(*l)) {
        Some(twice) => Err(invalid(format!("two of the grid's {name} lines are called `{twice}`"))),
        None => Ok(labels),
    }
}

impl AxisGrid {
    /// The grid's places and labels; an error for ones no grid can have.
    pub fn layout(&self, vals: &BTreeMap<String, Value>) -> Result<Layout> {
        let length = |e: &Expr| {
            let v = crate::eval::val(vals, e, Kind::Length)?;
            if v.is_finite() && (0.0..=MAX_LENGTH).contains(&v) { Ok(v) } else { Err(invalid("a grid's lines run on by 0 to 1e6 mm")) }
        };
        let beyond = |a: &Axis| {
            let [before, past] = &a.beyond;
            Ok::<_, DocError>([length(before)?, length(past)?])
        };
        let (xs, ys, zs) = (read_places(&self.x, "x", true)?, read_places(&self.y, "y", true)?, read_places(&self.z, "z", false)?);
        if (xs.len() + ys.len()) * zs.len() > MAX_LINES {
            return Err(invalid(format!("a grid has at most {MAX_LINES} lines on all its levels together")));
        }
        let labels = [
            read_labels(&self.x, "x", xs.len(), number)?,
            read_labels(&self.y, "y", ys.len(), letters)?,
            read_labels(&self.z, "z", zs.len(), |i| zs.get(i).map_or_else(String::new, |z| height(*z)))?,
        ];
        Ok(Layout { places: [xs, ys, zs], labels, beyond: [beyond(&self.x)?, beyond(&self.y)?, beyond(&self.z)?] })
    }
}

impl Placed {
    fn grid(&self) -> cad_geom::axis_grid::AxisGrid<'_> {
        cad_geom::axis_grid::AxisGrid {
            origin: self.plane.origin,
            axes: [self.plane.x, self.plane.y, self.plane.normal()],
            places: self.layout.places.each_ref().map(Vec::as_slice),
            beyond: self.layout.beyond,
        }
    }

    /// The lines to draw.
    pub fn lines(&self) -> Vec<GridLine> {
        self.grid().lines()
    }

    /// The label at an end of `line`, or None for the upright, whose levels have theirs.
    pub fn label(&self, line: &GridLine) -> Option<&str> {
        self.layout.labels.get(line.across).filter(|_| line.across < 2)?.get(line.index).map(String::as_str)
    }

    /// Every level's label and where it is on the upright.
    pub fn levels(&self) -> Vec<(&str, Vec3)> {
        let Some(upright) = self.lines().into_iter().find(|l| l.across == 2) else { return Vec::new() };
        let up = self.plane.normal();
        let [_, _, zs] = &self.layout.places;
        let [_, _, labels] = &self.layout.labels;
        let foot = upright.a - up * (upright.a - self.plane.origin).dot(up);
        labels.iter().zip(zs).map(|(l, z)| (l.as_str(), foot + up * *z)).collect()
    }

    /// Every crossing: the labels of its lines and level, and where it is.
    pub fn crossings(&self) -> impl Iterator<Item = ([&str; 3], Vec3)> + '_ {
        let [xs, ys, zs] = &self.layout.labels;
        let grid = self.grid();
        zs.iter().enumerate().flat_map(move |(k, z)| {
            ys.iter().enumerate().flat_map(move |(j, y)| {
                xs.iter().enumerate().filter_map(move |(i, x)| Some(([x.as_str(), y.as_str(), z.as_str()], grid.crossing([i, j, k])?)))
            })
        })
    }

    /// Where the lines called `at` cross.
    fn crossing(&self, at: [&str; 3]) -> Result<Vec3> {
        let mut index = [0; 3];
        for (((labels, wanted), i), name) in self.layout.labels.iter().zip(at).zip(&mut index).zip(["x", "y", "z"]) {
            *i = labels.iter().position(|l| l == wanted).ok_or_else(|| invalid(format!("the axis grid has no {name} line `{wanted}`")))?;
        }
        self.grid().crossing(index).ok_or_else(|| invalid("the axis grid has no such crossing"))
    }
}

/// Keeps the grid's origin in the model, once it has been checked.
pub(crate) fn evaluate(vals: &BTreeMap<String, Value>, grid: &AxisGrid, f: &Feature, st: &mut ModelState) -> Result<()> {
    grid.layout(vals)?;
    let origin = crate::eval::point(vals, &grid.origin)?;
    let plane = Plane::new(origin, Vec3::X, Vec3::Y).ok_or_else(|| invalid("the grid's origin must be finite"))?;
    st.construct.push(Construct { feature: f.id, name: f.name.clone(), geom: ConstructGeom::Plane(plane), bodies: Vec::new() });
    Ok(())
}

/// Grid `feature` on its `plane` as placed; None for a feature that is no grid.
pub fn placed(doc: &Document, feature: u64, plane: Plane) -> Option<Placed> {
    placed_with(doc, &doc.evaluation_values(), feature, plane)
}

fn placed_with(doc: &Document, vals: &BTreeMap<String, Value>, feature: u64, plane: Plane) -> Option<Placed> {
    let FeatureKind::AxisGrid { grid } = &doc.feature(feature)?.kind else { return None };
    Some(Placed { plane, layout: grid.layout(vals).ok()?, color: grid.color, magnetic: grid.magnetic })
}

/// Where the lines called `at` of grid `feature` cross, in the state `st` of the frame asked for.
pub(crate) fn crossing(doc: &Document, vals: &BTreeMap<String, Value>, st: &ModelState, feature: FeatureId, at: [&str; 3]) -> Result<Vec3> {
    let plane = st.construct.iter().find(|c| c.feature == feature.0).and_then(|c| match &c.geom {
        ConstructGeom::Plane(p) => Some(*p),
        _ => None,
    });
    plane
        .and_then(|plane| placed_with(doc, vals, feature.0, plane))
        .ok_or_else(|| invalid("the axis grid is deleted, suppressed or later in the history"))?
        .crossing(at)
}

impl Document {
    /// After an edit of grid `feature`, which was `was`: a steel beam attached to a line that has
    /// only another label now follows it. A line is taken for the same one when its axis has as
    /// many lines as before and its old label is on none of them.
    pub fn follow_grid_labels(&mut self, feature: u64, was: &FeatureKind) {
        let vals = self.evaluation_values();
        let labels = |kind: &FeatureKind| match kind {
            FeatureKind::AxisGrid { grid } => grid.layout(&vals).ok().map(|l| l.labels),
            _ => None,
        };
        let (Some(old), Some(new)) = (labels(was), self.feature(feature).and_then(|f| labels(&f.kind))) else { return };
        let renamed: Vec<BTreeMap<String, String>> = old
            .into_iter()
            .zip(new)
            .map(|(old, new)| {
                let same = old.len() == new.len();
                let moved = old.into_iter().zip(new.clone()).filter(|(o, n)| same && o != n && !new.contains(o));
                moved.collect()
            })
            .collect();
        if renamed.iter().all(BTreeMap::is_empty) {
            return;
        }
        for f in &mut self.features {
            let FeatureKind::SteelBeam { beam } = &mut f.kind else { continue };
            for to in [&mut beam.start_at, &mut beam.end_at].into_iter().flatten() {
                let crate::steel_beam::Attach::Grid { grid, x, y, z } = to else { continue };
                if grid.0 != feature {
                    continue;
                }
                for (label, renamed) in [x, y, z].into_iter().zip(&renamed) {
                    if let Some(now) = renamed.get(label) {
                        label.clone_from(now);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(places: &str, labels: &str) -> Axis {
        Axis { places: places.into(), labels: labels.into(), beyond: ["2000 mm".into(), "2000 mm".into()] }
    }

    fn grid(x: Axis, y: Axis, z: Axis) -> AxisGrid {
        AxisGrid { origin: ["0".into(), "0".into(), "0".into()], x, y, z, color: DEFAULT_COLOR, magnetic: true }
    }

    #[test]
    fn places_run_on_across_x_and_y_and_are_heights_on_z() {
        let l = grid(axis("0 2*6000 4500.5", ""), axis("-100 5000", "K"), axis("0 4000 8000", "EG OG")).layout(&BTreeMap::new()).unwrap();
        assert_eq!(l.places, [vec![0.0, 6000.0, 12000.0, 16500.5], vec![-100.0, 4900.0], vec![0.0, 4000.0, 8000.0]]);
        assert_eq!(
            l.labels,
            [vec!["1", "2", "3", "4"], vec!["K", "B"], vec!["EG", "OG", "+8000"]].map(|l| l.into_iter().map(String::from).collect::<Vec<_>>())
        );
        assert_eq!([0, 25, 26, 701, 702].map(letters), ["A", "Z", "AA", "ZZ", "AAA"]);
    }

    #[test]
    fn places_and_labels_no_grid_can_have_are_refused() {
        let ok = || axis("0 6000", "");
        for (x, z) in [
            (axis("", ""), ok()),
            (axis("0 6000,5", ""), ok()),
            (axis("0 0*6000", ""), ok()),
            (axis("0 -6000", ""), ok()),
            (axis("0 0", ""), ok()),
            (axis("0 201*10", ""), ok()),
            (axis("0 99999999999999999999*10", ""), ok()),
            (axis("nan", ""), ok()),
            (axis("0 1e7", ""), ok()),
            (axis("0 6000", "A A"), ok()),
            (axis("0 6000", "2"), ok()),
            (axis("0 199*10", ""), axis("0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25", "")),
            (ok(), axis("4000 0", "")),
        ] {
            assert!(grid(x.clone(), ok(), z.clone()).layout(&BTreeMap::new()).is_err(), "{x:?} {z:?}");
        }
    }
}
