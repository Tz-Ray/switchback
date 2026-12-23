//! The ground: heights on a square grid.

use crate::plan::{Point, point};

#[derive(Clone, Debug)]
pub struct Terrain {
    /// Where the first height is: the south-west corner
    pub corner: Point,
    /// The distance between neighbours
    pub cell: f64,
    pub columns: usize,
    pub rows: usize,
    /// From west to east, and row by row from south to north
    pub heights: Vec<f32>,
}

impl Terrain {
    pub fn new(corner: Point, cell: f64, columns: usize, rows: usize, height: impl Fn(Point) -> f64) -> Terrain {
        let at = |i: usize| corner + point((i % columns) as f64 * cell, (i / columns) as f64 * cell);
        Terrain { corner, cell, columns, rows, heights: (0..columns * rows).map(|i| height(at(i)) as f32).collect() }
    }

    /// The point furthest from the corner
    pub fn far(&self) -> Point {
        self.corner + point((self.columns - 1) as f64, (self.rows - 1) as f64) * self.cell
    }

    pub fn contains(&self, p: Point) -> bool {
        let far = self.far();
        p.x >= self.corner.x && p.y >= self.corner.y && p.x <= far.x && p.y <= far.y
    }

    /// The height of the ground, evenly between the four heights around. Beyond the edge it is that of the nearest place inside.
    pub fn height(&self, p: Point) -> f64 {
        let place = |value: f64, count: usize| {
            let at = (value / self.cell).clamp(0.0, (count - 1) as f64);
            let low = (at as usize).min(count - 2);
            (low, at - low as f64)
        };
        let (column, right) = place(p.x - self.corner.x, self.columns);
        let (row, up) = place(p.y - self.corner.y, self.rows);
        let at = |c: usize, r: usize| f64::from(self.heights[r * self.columns + c]);
        let south = at(column, row) * (1.0 - right) + at(column + 1, row) * right;
        let north = at(column, row + 1) * (1.0 - right) + at(column + 1, row + 1) * right;
        south * (1.0 - up) + north * up
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slope_stays_a_slope() {
        let slope = |p: Point| 100.0 + 0.1 * p.x - 0.05 * p.y;
        let t = Terrain::new(point(500.0, 1000.0), 10.0, 21, 11, slope);
        for p in [point(500.0, 1000.0), point(533.3, 1077.7), point(700.0, 1100.0)] {
            assert!((t.height(p) - slope(p)).abs() < 1e-4 && t.contains(p));
        }
        assert_eq!(t.height(point(0.0, 1000.0)), t.height(point(500.0, 1000.0)));
        assert!(!t.contains(point(701.0, 1050.0)));
    }
}
