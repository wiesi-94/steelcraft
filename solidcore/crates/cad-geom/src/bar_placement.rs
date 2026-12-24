//! Placement maths of a bar on the line between two points, or along a path of lines and arcs:
//! where its ends are once each is moved along the bar's own axes, and how far its section moves
//! so that it lies on one side of the line or centred on it. SolidCraft's steel beam calls it and keeps the choices:
//! which sides there are, what they are called and which way is up.
//!
//! The axes are `along` the bar, `left` seen along it and `up`, unit and square to one another.
//! A section is drawn with `left` as its x and `up` as its y. Nothing here panics; a value that is
//! not finite gives a result that is not.

use cad_values::{Vec2, Vec3};

use crate::path::{PathSpan, rotate_about};
use crate::vec_geom::Vec3Geom;

/// Where a section lies along one of its directions, seen from the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lie {
    /// Centred on the line; the offset moves it the positive way.
    Centred,
    /// All of it on the positive side; the offset moves it further that way.
    Positive,
    /// All of it on the negative side; the offset moves it further that way.
    Negative,
}

/// `point` moved by `by` along the bar's axes (`along`, `left`, `up`).
pub fn moved_end(point: Vec3, [along, left, up]: [Vec3; 3], by: Vec3) -> Vec3 {
    point + along * by.x + left * by.y + up * by.z
}

/// The unit direction of a bar running along `run`, whose points lie `line` apart. None when it is
/// shorter than `least`, or when moving its ends has turned it back on (or square to) `line`.
pub fn run_direction(line: Vec3, run: Vec3, least: f64) -> Option<Vec3> {
    if run.len() >= least && run.dot(line) > 0.0 {
        run.normalized()
    } else {
        None
    }
}

/// How far a section reaching from `low` to `high` moves along one direction to lie as `lie`
/// says, `offset` further.
pub fn shift(low: f64, high: f64, lie: Lie, offset: f64) -> f64 {
    match lie {
        Lie::Centred => offset - (low + high) / 2.0,
        Lie::Positive => offset - low,
        Lie::Negative => -offset - high,
    }
}

/// [`shift`] along both directions of a section with the bounding box `low` to `high`: `x` and
/// `y` are each a lie and its offset.
pub fn section_shift(low: Vec2, high: Vec2, x: (Lie, f64), y: (Lie, f64)) -> Vec2 {
    Vec2::new(
        shift(low.x, high.x, x.0, x.1),
        shift(low.y, high.y, y.0, y.1),
    )
}

/// The whole length of `path`. None when a span of it does not evaluate.
pub fn path_length(path: &[PathSpan]) -> Option<f64> {
    path.iter().map(PathSpan::length).sum()
}

/// `path` the other way round.
pub fn path_reversed(path: &[PathSpan]) -> Vec<PathSpan> {
    path.iter().rev().map(PathSpan::reversed).collect()
}

/// `path` with its end moved `by` along it: on, straight along its last direction, or back, cut
/// where it then ends. None when less than `least` of it is left, or a cut falls in a free-form
/// span.
pub fn path_end_moved(path: &[PathSpan], by: f64, least: f64) -> Option<Vec<PathSpan>> {
    let total = path_length(path)?;
    if !(by.is_finite() && total + by >= least) {
        return None;
    }
    let mut out = path.to_vec();
    if by > 0.0 {
        let last = out.last()?;
        let (end, (_, direction)) = (last.end(), last.tangents()?);
        match out.last_mut()? {
            PathSpan::Line { b, .. } => *b = end + direction * by,
            _ => out.push(PathSpan::Line {
                a: end,
                b: end + direction * by,
            }),
        }
    }
    let mut left = -by;
    while left > 0.0 {
        let last = out.pop()?;
        let length = last.length()?;
        // A sliver no longer than `least` goes with the cut.
        if left < length - least {
            let share = 1.0 - left / length;
            out.push(match last {
                PathSpan::Line { a, .. } => PathSpan::Line {
                    a,
                    b: last.along(share)?.0,
                },
                PathSpan::Arc {
                    a,
                    center,
                    axis,
                    angle,
                } => PathSpan::Arc {
                    a,
                    center,
                    axis,
                    angle: angle * share,
                },
                PathSpan::Curve { .. } | PathSpan::Bezier(_) => return None,
            });
        }
        left -= length;
    }
    if out.is_empty() { None } else { Some(out) }
}

/// `path` with its start moved `by` along it, as [`path_end_moved`] moves its end (a positive
/// `by` shortens it), and the section's `axes` at the start carried to the new one.
pub fn path_start_moved(
    path: &[PathSpan],
    axes: [Vec3; 2],
    by: f64,
    least: f64,
) -> Option<(Vec<PathSpan>, [Vec3; 2])> {
    let out = path_reversed(&path_end_moved(&path_reversed(path), -by, least)?);
    let mut axes = axes;
    let mut left = by;
    for span in path {
        let length = span.length()?;
        if left <= 0.0 {
            break;
        }
        if let PathSpan::Arc { axis, angle, .. } = span {
            let k = axis.normalized()?;
            let turn = angle * (left / length).min(1.0);
            axes = axes.map(|v| rotate_about(v, Vec3::ZERO, k, turn));
        }
        left -= length;
    }
    Some((out, axes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

    /// 100 along X, then a quarter turn left of radius 200.
    fn bent() -> Vec<PathSpan> {
        let a = Vec3::new(100.0, 0.0, 0.0);
        vec![
            PathSpan::Line {
                a: Vec3::ZERO,
                b: a,
            },
            PathSpan::Arc {
                a,
                center: Vec3::new(100.0, 200.0, 0.0),
                axis: Vec3::Z,
                angle: FRAC_PI_2,
            },
        ]
    }

    #[test]
    fn a_paths_end_runs_on_straight_or_is_cut_back() {
        let path = bent();
        let arc = 200.0 * FRAC_PI_2;
        let longer = path_end_moved(&path, 50.0, 1e-3).unwrap();
        assert_eq!(longer.len(), 3);
        assert!(longer[2].end().dist(Vec3::new(300.0, 250.0, 0.0)) < 1e-9);
        assert!((path_length(&longer).unwrap() - 150.0 - arc).abs() < 1e-9);
        let half = path_end_moved(&path, -arc / 2.0, 1e-3).unwrap();
        assert!(
            matches!(half[1], PathSpan::Arc { angle, .. } if (angle - FRAC_PI_4).abs() < 1e-12)
        );
        // The whole arc and 40 of the line.
        let short = path_end_moved(&path, -arc - 40.0, 1e-3).unwrap();
        assert_eq!(short.len(), 1);
        assert!(short[0].end().dist(Vec3::new(60.0, 0.0, 0.0)) < 1e-9);
        assert_eq!(path_end_moved(&path, -arc - 100.0, 1e-3), None);
        assert_eq!(path_end_moved(&path, f64::NAN, 1e-3), None);
        assert_eq!(path_end_moved(&[], 10.0, 1e-3), None);
    }

    #[test]
    fn a_paths_start_carries_the_section_with_it() {
        let axes = [Vec3::Y, Vec3::Z];
        let (longer, same) = path_start_moved(&bent(), axes, -25.0, 1e-3).unwrap();
        assert_eq!(same, axes);
        assert!(longer[0].start().dist(Vec3::new(-25.0, 0.0, 0.0)) < 1e-9);
        // Past the line and half the arc: the section has turned 45 degrees with the path.
        let by = 100.0 + 100.0 * FRAC_PI_2;
        let (shorter, [left, up]) = path_start_moved(&bent(), axes, by, 1e-3).unwrap();
        assert_eq!(shorter.len(), 1);
        let h = std::f64::consts::FRAC_1_SQRT_2;
        assert!(left.dist(Vec3::new(-h, h, 0.0)) < 1e-9 && up.dist(Vec3::Z) < 1e-9);
        assert!(shorter[0].tangents().unwrap().0.dist(Vec3::new(h, h, 0.0)) < 1e-9);
    }

    #[test]
    fn an_end_moves_along_the_bars_own_axes() {
        // A bar along world Y: its left is world -X.
        let axes = [Vec3::Y, Vec3::new(-1.0, 0.0, 0.0), Vec3::Z];
        assert_eq!(
            moved_end(Vec3::new(1.0, 2.0, 3.0), axes, Vec3::new(10.0, 20.0, 30.0)),
            Vec3::new(-19.0, 12.0, 33.0)
        );
    }

    #[test]
    fn a_bar_has_a_direction_until_its_ends_pass_each_other() {
        let line = Vec3::new(0.0, 100.0, 0.0);
        assert_eq!(run_direction(line, line, 1e-3), Some(Vec3::Y));
        assert_eq!(run_direction(line, Vec3::new(0.0, -5.0, 0.0), 1e-3), None);
        assert_eq!(run_direction(line, Vec3::new(5.0, 0.0, 0.0), 1e-3), None);
        assert_eq!(run_direction(line, Vec3::new(0.0, 1e-4, 0.0), 1e-3), None);
        assert_eq!(run_direction(Vec3::ZERO, Vec3::ZERO, 1e-3), None);
        assert_eq!(
            run_direction(line, Vec3::new(0.0, f64::NAN, 0.0), 1e-3),
            None
        );
    }

    #[test]
    fn a_section_lies_on_the_side_asked_for() {
        // From -2 to 4: 6 wide, its middle at 1.
        assert_eq!(shift(-2.0, 4.0, Lie::Centred, 0.0), -1.0);
        assert_eq!(shift(-2.0, 4.0, Lie::Centred, 5.0), 4.0);
        // Its low end comes to 5, its high end to -5.
        assert_eq!(shift(-2.0, 4.0, Lie::Positive, 5.0), 7.0);
        assert_eq!(shift(-2.0, 4.0, Lie::Negative, 5.0), -9.0);
        let by = section_shift(
            Vec2::new(-2.0, -10.0),
            Vec2::new(4.0, 10.0),
            (Lie::Centred, 0.0),
            (Lie::Negative, 0.0),
        );
        assert_eq!(by, Vec2::new(-1.0, -10.0));
    }
}
