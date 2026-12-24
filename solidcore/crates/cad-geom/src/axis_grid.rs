//! A building's axis grid: lines across one another at given places on every level. It gives the
//! lines to draw and the points where they cross. SolidCraft's axis grid calls it and keeps the
//! choices: how the places are typed, what the lines are called and how they look. Nothing here
//! panics; a value that is not finite gives a result that is not.

use cad_values::Vec3;

/// A grid laid out: where its origin is, which way its x, y and z run (unit and square to one
/// another), and where its lines cross those.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisGrid<'a> {
    /// The grid's origin.
    pub origin: Vec3,
    /// The unit directions of its x, y and z.
    pub axes: [Vec3; 3],
    /// Where the lines along y cross x, those along x cross y, and the levels are on z.
    pub places: [&'a [f64]; 3],
    /// How far the lines along x and along y, and the level marks on z, run on before the first
    /// and past the last place.
    pub beyond: [[f64; 2]; 3],
}

/// One line of a grid on one level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLine {
    /// The axis it has its place on: 0 for a line at an x (running along y), 1 for one at a y,
    /// 2 for an upright.
    pub across: usize,
    /// Which place on that axis; for an upright, 0.
    pub index: usize,
    /// Which level it is on; for an upright, 0.
    pub level: usize,
    /// Its lower end.
    pub a: Vec3,
    /// Its upper end.
    pub b: Vec3,
}

impl AxisGrid<'_> {
    /// The point at `x`, `y` and `z` from the grid's origin, along its axes.
    pub fn at(&self, [x, y, z]: [f64; 3]) -> Vec3 {
        let [i, j, k] = self.axes;
        self.origin + i * x + j * y + k * z
    }

    /// Where line `i` at an x, line `j` at a y and level `k` cross. None for one there is not.
    pub fn crossing(&self, [i, j, k]: [usize; 3]) -> Option<Vec3> {
        let [xs, ys, zs] = self.places;
        Some(self.at([*xs.get(i)?, *ys.get(j)?, *zs.get(k)?]))
    }

    /// From where to where the lines along axis `n` run. None without a place on it.
    fn span(&self, n: usize) -> Option<[f64; 2]> {
        let (places, [before, past]) = (self.places.get(n)?, *self.beyond.get(n)?);
        let low = places.iter().copied().reduce(f64::min)?;
        let high = places.iter().copied().reduce(f64::max)?;
        Some([low - before, high + past])
    }

    /// Every line of the grid, level by level, and one upright through the first crossing that
    /// the levels are marked on.
    pub fn lines(&self) -> Vec<GridLine> {
        let [xs, ys, zs] = self.places;
        let (Some([x0, x1]), Some([y0, y1]), Some([z0, z1])) =
            (self.span(0), self.span(1), self.span(2))
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (level, &z) in zs.iter().enumerate() {
            let line = |across, index, a, b| GridLine {
                across,
                index,
                level,
                a: self.at(a),
                b: self.at(b),
            };
            out.extend(
                xs.iter()
                    .enumerate()
                    .map(|(i, &x)| line(0, i, [x, y0, z], [x, y1, z])),
            );
            out.extend(
                ys.iter()
                    .enumerate()
                    .map(|(i, &y)| line(1, i, [x0, y, z], [x1, y, z])),
            );
        }
        if zs.len() > 1 {
            out.push(GridLine {
                across: 2,
                index: 0,
                level: 0,
                a: self.at([x0, y0, z0]),
                b: self.at([x0, y0, z1]),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> AxisGrid<'static> {
        AxisGrid {
            origin: Vec3::new(100.0, 0.0, 0.0),
            // Turned a quarter about z.
            axes: [Vec3::Y, Vec3::new(-1.0, 0.0, 0.0), Vec3::Z],
            places: [&[0.0, 6000.0, 12000.0], &[0.0, 5000.0], &[0.0, 4000.0]],
            beyond: [[1000.0, 2000.0], [500.0, 0.0], [0.0, 300.0]],
        }
    }

    #[test]
    fn lines_cross_at_their_places_in_the_grids_own_axes() {
        assert_eq!(
            grid().crossing([1, 1, 1]),
            Some(Vec3::new(-4900.0, 6000.0, 4000.0))
        );
        assert_eq!(grid().crossing([3, 0, 0]), None);
    }

    #[test]
    fn lines_run_past_the_outer_places_on_every_level() {
        let lines = grid().lines();
        // Three and two on each of two levels, and the upright.
        assert_eq!(lines.len(), 11);
        let first = lines[0];
        assert_eq!((first.across, first.index, first.level), (0, 0, 0));
        assert_eq!(first.a, Vec3::new(600.0, 0.0, 0.0));
        assert_eq!(first.b, Vec3::new(-4900.0, 0.0, 0.0));
        let along_x = lines[3];
        assert_eq!(along_x.a, Vec3::new(100.0, -1000.0, 0.0));
        assert_eq!(along_x.b, Vec3::new(100.0, 14000.0, 0.0));
        assert_eq!(lines[10].b.z, 4300.0);
    }

    #[test]
    fn a_grid_without_places_has_no_lines() {
        let empty = AxisGrid {
            places: [&[], &[0.0], &[0.0]],
            ..grid()
        };
        assert!(empty.lines().is_empty());
        assert_eq!(empty.crossing([0, 0, 0]), None);
    }
}
