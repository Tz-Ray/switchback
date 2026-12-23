//! A bound that holds on the ground itself.
//!
//! The prices of a certificate prove a bound for the tables that the profile was made with. On real ground, areas are not quite those of the
//! tables, and they jump. But the same prices also prove a bound for the true areas. All that is needed is the least value at each station, and
//! for that, only one thing about the ground has to be known: the higher a road lies, the less there is to cut, and the more to fill.

use crate::corridor::cross;
use crate::layout::{Layout, Task};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// A road is never this far above or below the ground.
const FAR: f64 = 100.0;

struct Range {
    under: f64,
    low: f64,
    high: f64,
}

impl Ord for Range {
    fn cmp(&self, other: &Range) -> Ordering {
        other.under.total_cmp(&self.under) // the least first
    }
}
impl PartialOrd for Range {
    fn partial_cmp(&self, other: &Range) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Range {
    fn eq(&self, other: &Range) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Range {}

/// No height between `low` and `high` makes `cut * (area to cut) + fill * (area to fill) + tilt * height` less than this, and one hardly makes
/// it more. Between two heights it cannot be less than with the cut of the upper and the fill of the lower one. The range that could have the
/// least is halved until there is nothing left to gain.
pub fn least(mut areas: impl FnMut(f64) -> (f64, f64), [cut, fill, tilt]: [f64; 3], low: f64, high: f64) -> f64 {
    assert!(cut >= 0.0 && fill >= 0.0);
    let value = |z: f64, a: (f64, f64)| cut * a.0 + fill * a.1 + tilt * z;
    let mut range = |low: f64, high: f64, best: &mut f64| {
        let (a, b) = (areas(low), areas(high));
        *best = best.min(value(low, a)).min(value(high, b));
        Range { under: cut * b.0 + fill * a.1 + (tilt * low).min(tilt * high), low, high }
    };
    let mut best = f64::INFINITY;
    let mut ranges = BinaryHeap::from([range(low, high, &mut best)]);
    loop {
        let Range { under, low, high } = ranges.pop().expect("each range that goes leaves two others");
        if best - under <= 0.01 + 1e-7 * best.abs() || high - low < 1e-4 {
            return under;
        }
        let middle = 0.5 * (low + high);
        ranges.push(range(low, middle, &mut best));
        ranges.push(range(middle, high, &mut best));
    }
}

impl Task<'_> {
    /// No profile along this line that obeys the rules has cheaper earthworks than this.
    pub fn proven(&self, layout: &Layout) -> f64 {
        let sections = crate::corridor::sections(self.terrain, &self.design, &layout.poses, self.ends);
        let limits = self.limits(&layout.poses, &sections);
        let problem = self.problem(layout.step, &sections, &limits, &layout.pairs);
        let areas = |i: usize, z: f64| cross(self.terrain, &self.design, &layout.poses[i], z).areas;
        problem.bound_with(&layout.profile.certificate, |i, factors, fixed| match fixed {
            Some(z) => {
                let (cut, fill) = areas(i, z);
                factors[0] * cut + factors[1] * fill + factors[2] * z
            }
            None => {
                let ground = self.terrain.height(layout.poses[i].at);
                least(|z| areas(i, z), factors, ground - FAR, ground + FAR)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_below_the_least_even_if_areas_jump() {
        let areas = |z: f64| {
            let cut = (12.0 - z).max(0.0).powi(2) + if z < 7.3 { 25.0 } else { 0.0 };
            let fill = 4.0 * (z - 5.0).max(0.0) + if z > 9.1 { 40.0 } else { 0.0 };
            (cut, fill)
        };
        for factors in [[1.0, 1.0, 0.0], [3.0, 0.5, -2.0], [0.2, 2.0, 5.0], [1.0, 1.0, -30.0], [0.0, 1.0, -3.9]] {
            let found = least(areas, factors, -50.0, 60.0);
            let tried = (0..=1_100_000).map(|i| -50.0 + 1e-4 * f64::from(i)).map(|z| {
                let (cut, fill) = areas(z);
                factors[0] * cut + factors[1] * fill + factors[2] * z
            });
            let tried = tried.fold(f64::INFINITY, f64::min);
            assert!(found <= tried + 1e-9 && found > tried - 0.05, "{factors:?}: {found} {tried}");
        }
    }
}
