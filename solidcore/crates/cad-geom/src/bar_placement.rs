//! Placement maths of a straight bar on the line between two points: where its ends are once
//! each is moved along the bar's own axes, and how far its section moves so that it lies on one
//! side of the line or centred on it. SolidCraft's steel beam calls it and keeps the choices:
//! which sides there are, what they are called and which way is up.
//!
//! The axes are `along` the bar, `left` seen along it and `up`, unit and square to one another.
//! A section is drawn with `left` as its x and `up` as its y. Nothing here panics; a value that is
//! not finite gives a result that is not.

use cad_values::{Vec2, Vec3};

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

#[cfg(test)]
mod tests {
    use super::*;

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
