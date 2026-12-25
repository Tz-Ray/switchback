//! A bound that holds on the ground itself.
//!
//! The prices of a certificate prove a bound for the tables that the profile was made with. On real ground, areas are not quite those of the
//! tables, and they jump. But the same prices also prove a bound for the true areas. All that is needed is the least value at each station, and
//! for that, only one thing about the ground has to be known: the higher a road lies, the less there is to cut, and the more to fill.
//!
//! A road is planned with stricter rules than those it is checked against. The proof is about the latter, so it needs prices of its own.

use crate::corridor::{cross, reaching, sections};
use crate::layout::{Layout, Task};
use crate::profile::Certificate;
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

/// A bound, and the prices from which anybody can work it out again
#[derive(Clone, Debug)]
pub struct Proof {
    pub bound: f64,
    pub certificate: Certificate,
}

impl Task<'_> {
    /// No profile along this line that passes the check has cheaper earthworks than this.
    ///
    /// It uses the steepest grade, the sharpest crests and sags, where slopes have to reach the ground, and both ends. The other rules can only
    /// make a road dearer. The prices of the layout itself would prove too much: when a road is planned, its slopes end earlier than they must,
    /// and its legs keep away from each other. So the best profile is looked for once more, without that.
    pub fn proven(&self, layout: &Layout) -> Proof {
        let poses = &layout.poses;
        let sections = sections(self.terrain, &self.design, poses, self.ends);
        let limits = self.limits_between(poses, poses.iter().map(|p| reaching(self.terrain, &self.design, p)));
        let problem = self.problem(layout.step, &sections, &limits, &[]);
        // Any prices prove something. If no profile obeys the rules, there are no better ones than those of the layout.
        let certificate =
            problem.solve(1e-6).map_or_else(|| Certificate { pairs: Vec::new(), ..layout.profile.certificate.clone() }, |p| p.certificate);
        let areas = |i: usize, z: f64| cross(self.terrain, &self.design, &poses[i], z).areas;
        let bound = problem.bound_with(&certificate, |i, factors, fixed| match fixed {
            Some(z) => {
                let (cut, fill) = areas(i, z);
                factors[0] * cut + factors[1] * fill + factors[2] * z
            }
            None => {
                let ground = self.terrain.height(poses[i].at);
                least(|z| areas(i, z), factors, ground - FAR, ground + FAR)
            }
        });
        // Where there is nothing to do, rounding could leave a little less than nothing.
        Proof { bound: if bound > 0.0 { bound } else { 0.0 }, certificate }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{Finished, Road};
    use crate::corridor::Ends;
    use crate::design::Design;
    use crate::grades::{Rules, build};
    use crate::plan::{Curve, point};
    use crate::profile::{Pair, Prices};
    use crate::terrain::Terrain;

    #[test]
    fn no_road_that_passes_the_check_costs_less_than_the_bound() {
        // Two legs 88 m apart on a slope of 62 %, which becomes gentler where the road turns
        let hillside = Terrain::new(point(0.0, 0.0), 10.0, 201, 201, |p| {
            let (begin, end) = (((p.x - 200.0) / 200.0).clamp(0.0, 1.0), ((p.x - 500.0) / 650.0).clamp(0.0, 1.0));
            400.0 + (0.5 + 0.12 * begin - 0.5 * end) * (p.y - 600.0) + 0.8 * (p.x * 0.02).sin()
        });
        let prices = Prices { cut: 26.0, fill: 6.5, borrow: 26.0, waste: 10.5, haul: 0.004, yields: 0.92 };
        let design = Design::new(25, false).unwrap();
        let rules = Rules { grade: design.grade, crest: design.crest, sag: design.sag, shortest: design.shortest, worth: 4800.0 };
        let curves = [Curve { centre: point(1100.0, 644.0), radius: 43.0, left: true, spiral: design.spiral }];
        let (from, to) = (point(200.0, 600.0), point(200.0, 688.0));
        let task = Task { terrain: &hillside, design, prices, paving: 800.0, ends: Ends::Exactly, from, to };
        let layout = task.lay(&curves, 10.0, 1e-6, f64::INFINITY).unwrap();
        let bound = task.proven(&layout).bound;
        let sections = sections(&hillside, &task.design, &layout.poses, task.ends);
        let limits = task.limits(&layout.poses, &sections);
        let cost = |pairs: &[Pair]| {
            let problem = task.problem(layout.step, &sections, &limits, pairs);
            let grades = build(&problem, rules, &problem.solve(1e-6).unwrap().heights, 1e9).unwrap();
            let heights = grades.heights(sections.len());
            let areas: Vec<_> = layout.poses.iter().zip(&heights).map(|(p, z)| cross(&hillside, &task.design, p, *z).areas).collect();
            let road = Road { design: task.design.clone(), plan: layout.plan.clone(), grades };
            let broken: Vec<_> = Finished::new(&road, &hillside).check().into_iter().filter(|f| f.must && !f.kept).map(|f| f.what).collect();
            assert!(broken.is_empty(), "{broken:?}");
            problem.cost_of(&areas)
        };
        // As it is planned, and without the distance that planning keeps between legs, which the check does not ask for
        let (planned, free) = (cost(&layout.pairs), cost(&[]));
        println!("proven {bound:.0}; planned {planned:.0}, free {free:.0}");
        assert!(free < 0.95 * planned, "{free} {planned}");
        assert!(free >= bound && bound > 0.8 * free, "{free} {bound}");
    }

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
