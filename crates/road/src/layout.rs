//! A road between two places: what it costs, and how to make it cheaper by moving its curves.

use crate::corridor::{Ends, section, sections, stations};
use crate::design::Design;
use crate::interior::dot;
use crate::plan::{Curve, Misfit, Plan, Point, Pose, point};
use crate::profile::{Limits, Pair, Prices, Problem, Profile};
use crate::quadratic::{Limit, least};
use crate::search::fit;
use crate::section::Section;
use crate::terrain::Terrain;

const FAR: f64 = 25.0;

/// What is given
pub struct Task<'a> {
    pub terrain: &'a Terrain,
    pub design: Design,
    pub prices: Prices,
    /// What a metre of road costs without its earthworks
    pub paving: f64,
    /// Exactly for a finished road, gradually while it still moves
    pub ends: Ends,
    pub from: Point,
    pub to: Point,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// The curves do not fit together.
    Plan(Misfit),
    /// No profile was found that obeys the limits, usually because the road is too short for its climb.
    Steep,
    /// It leaves the known ground.
    Outside,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub curves: Vec<Curve>,
    pub plan: Plan,
    /// Stations of equal distance
    pub poses: Vec<Pose>,
    pub step: f64,
    pub profile: Profile,
    /// Legs of the road that lie above each other
    pub pairs: Vec<Pair>,
    /// Paving and earthworks
    pub cost: f64,
}

impl Layout {
    /// What is to become small
    pub fn total(&self) -> f64 {
        self.cost + self.profile.fine
    }
}

impl Task<'_> {
    /// What a profile has to obey at each station while it is planned
    pub fn limits(&self, poses: &[Pose], sections: &[Section]) -> Vec<Limits> {
        self.limits_between(poses, sections.iter().map(|s| s.within))
    }

    /// The same, if slopes reach the ground between these heights
    pub(crate) fn limits_between(&self, poses: &[Pose], within: impl Iterator<Item = (f64, f64)>) -> Vec<Limits> {
        let d = &self.design;
        let of = |(pose, (low, high)): (&Pose, (f64, f64))| {
            // A road is never so far from the ground that what is beyond this would matter.
            let ground = self.terrain.height(pose.at);
            let lowest = if low > ground - FAR { low } else { f64::NEG_INFINITY };
            let highest = if high < ground + FAR { high } else { f64::INFINITY };
            Limits { rise: d.grade, fall: d.grade, crest: d.crest, sag: d.sag, lowest, highest }
        };
        poses.iter().zip(within).map(of).collect()
    }

    pub fn problem<'a>(&self, step: f64, sections: &'a [Section], limits: &'a [Limits], pairs: &'a [Pair]) -> Problem<'a> {
        Problem { step, sections, limits, prices: self.prices, start: self.terrain.height(self.from), end: self.terrain.height(self.to), pairs }
    }

    /// The best profile along these curves and what it costs. `spacing`: about how far stations are apart. `fine`: what it costs to break rules
    /// that must hold in the end, for each metre of height by which a grade or a curve in the profile is exceeded, or a leg is too high above
    /// another. As long as a road is still being improved, prices are better than walls: it does not get stuck at them.
    pub fn lay(&self, curves: &[Curve], spacing: f64, tolerance: f64, fine: f64) -> Result<Layout, Trouble> {
        let plan = Plan::new(self.from, curves, self.to).map_err(Trouble::Plan)?;
        let count = ((plan.length() / spacing).ceil() as usize).max(4) + 1;
        self.lay_along(curves, plan, count, tolerance, fine)
    }

    fn lay_along(&self, curves: &[Curve], plan: Plan, count: usize, tolerance: f64, fine: f64) -> Result<Layout, Trouble> {
        let step = plan.length() / (count - 1) as f64;
        let poses = stations(&plan, count, &self.design);
        if poses.iter().any(|p| !self.terrain.contains(p.at)) {
            return Err(Trouble::Outside);
        }
        let pairs = self.pairs(&poses, step);
        let profile = self.profile(&poses, step, &pairs, tolerance, fine).ok_or(Trouble::Steep)?;
        Ok(Layout { curves: curves.to_vec(), cost: self.paving * plan.length() + profile.cost, plan, poses, step, pairs, profile })
    }

    /// The best profile for a line that is given by places `step` apart
    pub fn profile(&self, poses: &[Pose], step: f64, pairs: &[Pair], tolerance: f64, fine: f64) -> Option<Profile> {
        let sections = sections(self.terrain, &self.design, poses, self.ends);
        let limits = self.limits(poses, &sections);
        self.problem(step, &sections, &limits, pairs).solve_with(tolerance, fine)
    }

    /// How wide the road is with its ditch, and a metre to spare for what a profile that can be built does differently
    fn width(&self) -> f64 {
        let shape = &self.design.shape;
        2.0 * (shape.lane + shape.shoulder) + shape.ditch + 1.0
    }

    /// Legs of a road that climbs in bends lie above each other. For each station, the nearest places on all legs that come later and may be
    /// too close. This is for planning only: it asks for more than the check, which looks at whether slopes overlap. So no proof may use it.
    pub fn pairs(&self, poses: &[Pose], step: f64) -> Vec<Pair> {
        let mut pairs = Vec::new();
        let grounds: Vec<f64> = poses.iter().map(|p| self.terrain.height(p.at)).collect();
        for (a, pose) in poses.iter().enumerate() {
            let away = |b: usize| (poses[b].at - pose.at).length();
            let mut b = a + (self.width() / step) as usize + 1;
            while b + 1 < poses.len() {
                let far = away(b);
                // 8 metres more than on the ground: roads are seldom that high or deep, compared to their other legs.
                let need = self.width() + self.design.shape.fill * ((grounds[b] - grounds[a]).abs() + 8.0);
                // On a half circle, the way along is at most pi/2 times the way across. Those are neighbours, not other legs.
                if (b - a) as f64 * step > 1.7 * far && far < need {
                    if far <= away(b - 1) && far <= away(b + 1) {
                        pairs.push(self.pair(poses, a, b, b));
                    }
                    b += 1;
                } else {
                    // What is far away stays far for a while.
                    b += (((far - need) / (step * (1.0 + self.design.shape.fill * 0.5))) as usize).max(1);
                }
            }
        }
        pairs
    }

    /// The pair of a station and the nearest place on one of the pieces between the stations before `from` and behind `to`
    fn pair(&self, poses: &[Pose], a: usize, from: usize, to: usize) -> Pair {
        let p = poses[a].at;
        let on = |b: usize| {
            let way = poses[b + 1].at - poses[b].at;
            let part = ((p - poses[b].at).dot(way) / way.dot(way)).clamp(0.0, 1.0);
            (b, part, (poses[b].at + way * part - p).length())
        };
        let (b, part, away) = (from - 1..=to).map(on).min_by(|x, y| x.2.total_cmp(&y.2)).expect("there is a piece");
        Pair { a, b, part, limit: (away - self.width()) / self.design.shape.fill }
    }

    /// What the earthworks at one place cost for a metre of road, at given prices, and between which heights slopes reach the ground. It has to be
    /// the same function of the height that the profile was made for: on steep ground large sums nearly cancel.
    fn earthworks(&self, pose: &Pose, z: f64, earth: f64) -> (f64, (f64, f64)) {
        let section = section(self.terrain, &self.design, pose, self.ends);
        let (cut, fill) = (section.cut(z).value, section.fill(z).value);
        ((self.prices.cut - earth * self.prices.yields) * cut + (self.prices.fill + earth) * fill, section.within)
    }
}

/// Tells quickly how the cost of a road changes if one of its curves changes a little.
///
/// The cost is the least over all heights of the greatest over all prices. If the curves change a little, heights and prices change too, but
/// around the best place that makes no difference to first order. So they can stay as they are, and nothing has to be solved again.
///
/// What is more, a curve changes the shape of the road only between its neighbours. Everything before and after just slides along itself a
/// little, because the stations have to share the new length.
struct Nearly<'a> {
    task: &'a Task<'a>,
    layout: &'a Layout,
    /// For each station: what a metre costs there and which heights are possible, and how that changes if the station moves a metre forward
    earthworks: Vec<([f64; 3], [f64; 3])>,
}

fn three((cost, (low, high)): (f64, (f64, f64))) -> [f64; 3] {
    [cost, low, high]
}

impl<'a> Nearly<'a> {
    fn new(task: &'a Task<'a>, layout: &'a Layout) -> Nearly<'a> {
        let certificate = &layout.profile.certificate;
        let earthworks = (0..layout.poses.len())
            .map(|i| {
                let (z, earth, by) = (layout.profile.heights[i], certificate.earth[i], 0.25);
                let at = |by: f64| task.earthworks(&layout.plan.watched(i as f64 * layout.step + by, task.design.watched()), z, earth);
                let (before, after) = (three(at(-by)), three(at(by)));
                (three(task.earthworks(&layout.poses[i], z, earth)), std::array::from_fn(|k| (after[k] - before[k]) / (2.0 * by)))
            })
            .collect();
        Nearly { task, layout, earthworks }
    }

    /// The same total as in `lay` but for what does not depend on the curves, for curves of which only one, `which`, is slightly different
    fn total(&self, curves: &[Curve], which: usize) -> Option<f64> {
        let (task, layout) = (self.task, self.layout);
        let plan = Plan::new(task.from, curves, task.to).ok()?;
        let count = layout.poses.len();
        let step = plan.length() / (count - 1) as f64;
        let first = if which == 0 { 0.0 } else { plan.spans[which - 1].0 };
        let last = plan.spans.get(which + 1).map_or(plan.length(), |s| s.1);
        let (prices, certificate) = (&task.prices, &layout.profile.certificate);
        let mut poses = Vec::with_capacity(count);
        let mut sum = task.paving * plan.length();
        // Where the slopes only just reach the ground, the heights that are possible count, too.
        let price = |i: usize, share: f64, [cost, low, high]: [f64; 3]| {
            let of = |price: f64, limit: f64| if price > 1e-3 { price * limit } else { 0.0 };
            share * cost + of(certificate.lowest[i], low) - of(certificate.highest[i], high)
        };
        for (i, (old, z)) in layout.poses.iter().zip(&layout.profile.heights).enumerate() {
            let station = i as f64 * step;
            let share = if i == 0 || i == count - 1 { 0.5 * step } else { step };
            if station >= first && station <= last {
                let pose = plan.watched(station, task.design.watched());
                sum += price(i, share, three(task.earthworks(&pose, *z, certificate.earth[i])));
                poses.push(pose);
            } else {
                let longer = if station > last { plan.length() - layout.plan.length() } else { 0.0 };
                let slides = station - longer - i as f64 * layout.step;
                let (here, slope) = &self.earthworks[i];
                sum += price(i, share, std::array::from_fn(|k| here[k] + slope[k] * slides));
                poses.push(Pose { at: old.at + Point::direction(old.angle) * slides, ..*old });
            }
        }
        let limits = &task.design;
        let total = |v: &[f64]| v.iter().sum::<f64>();
        // A longer road may climb and bend more, but earth has further to go.
        sum -= step * ((total(&certificate.rise) + total(&certificate.fall)) * limits.grade);
        sum -= step * step * (total(&certificate.crest) * limits.crest + total(&certificate.sag) * limits.sag);
        sum += step * prices.haul * total(&certificate.carried);
        // The place next to a station may slide along the other leg, but not further than to the next piece of it.
        let heights = &layout.profile.heights;
        for (old, (up, down)) in layout.pairs.iter().zip(&certificate.pairs) {
            let new = task.pair(&poses, old.a, old.b.max(1), (old.b + 1).min(count - 2));
            let higher = heights[new.b] + new.part * (heights[new.b + 1] - heights[new.b]) - heights[old.a];
            sum += (up - down) * higher - (up + down) * new.limit;
        }
        Some(sum)
    }
}

/// Moves the curves of a road so that it becomes cheaper, one step after the other. Each step is the best one for a simple picture of the
/// costs around the road as it is (sequential quadratic programming), within a distance over which that picture has proved to be right.
pub struct Refiner<'a> {
    pub task: &'a Task<'a>,
    pub best: Layout,
    spacing: f64,
    fine: f64,
    /// The centre and the radius of each curve
    unknowns: Vec<f64>,
    slope: Vec<f64>,
    /// An estimate of the matrix of second derivatives (BFGS)
    bend: Vec<Vec<f64>>,
    /// So far each unknown may move in a step, in metres
    trust: f64,
}

const TOLERANCE: f64 = 1e-6;
/// The least that is left of each straight line and each arc, in metres
const ROOM: f64 = 1.0;

impl<'a> Refiner<'a> {
    pub fn new(task: &'a Task<'a>, curves: &[Curve], spacing: f64, fine: f64) -> Result<Refiner<'a>, Trouble> {
        let best = task.lay(curves, spacing, TOLERANCE, fine)?;
        let unknowns = curves.iter().flat_map(|c| [c.centre.x, c.centre.y, c.radius]).collect();
        let mut refiner = Refiner { task, best, spacing, fine, unknowns, slope: Vec::new(), bend: Vec::new(), trust: 10.0 };
        refiner.restart();
        Ok(refiner)
    }

    /// Goes on from here with another fine for broken rules.
    pub fn stricter(&mut self, fine: f64) {
        if let Ok(best) = self.task.lay(&self.best.curves, self.spacing, TOLERANCE, fine) {
            (self.best, self.fine) = (best, fine);
            self.restart();
        }
    }

    fn restart(&mut self) {
        self.slope = self.slopes();
        let steep = self.slope.iter().map(|s| s * s).sum::<f64>().sqrt().max(1e-3);
        let n = self.unknowns.len();
        self.bend = (0..n).map(|i| (0..n).map(|j| if i == j { steep / 20.0 } else { 0.0 }).collect()).collect();
        self.trust = 10.0;
    }

    fn curves(&self, unknowns: &[f64]) -> Vec<Curve> {
        let with = |(c, u): (&Curve, &[f64])| Curve { centre: point(u[0], u[1]), radius: u[2].max(self.task.design.radius), ..*c };
        self.best.curves.iter().zip(unknowns.chunks(3)).map(with).collect()
    }

    fn moved(&self, i: usize, by: f64) -> Vec<Curve> {
        let mut unknowns = self.unknowns.clone();
        unknowns[i] += by;
        self.curves(&unknowns)
    }

    fn slopes(&self) -> Vec<f64> {
        let quick = Nearly::new(self.task, &self.best);
        let nearly = |i: usize, by: f64| quick.total(&self.moved(i, by), i / 3);
        let here = quick.total(&self.best.curves, 0).unwrap_or(self.best.total());
        // On real ground there are small jumps everywhere, so a tiny step would say nothing.
        let small = 0.25;
        let slope = |i: usize| match (nearly(i, -small), nearly(i, small)) {
            (Some(a), Some(b)) => (b - a) / (2.0 * small),
            (None, Some(b)) => (b - here) / small,
            (Some(a), None) => (here - a) / small,
            (None, None) => 0.0,
        };
        (0..self.unknowns.len()).map(slope).collect()
    }

    /// What no step may break: there is room for all spirals, no radius is too small, and nothing goes too far. `back`: where the last steps have
    /// taken a little too much room, this one gives it back.
    fn limits(&self, back: bool) -> Vec<Limit> {
        let n = self.unknowns.len();
        let room = &self.best.plan.room;
        let mut limits: Vec<Limit> =
            room.iter().map(|r| Limit { terms: Vec::new(), limit: if back { r - ROOM } else { (r - ROOM).max(0.0) } }).collect();
        for i in 0..n {
            let tiny = 1e-4;
            let Some((plan, by)) =
                [tiny, -tiny].into_iter().find_map(|by| Some((Plan::new(self.task.from, &self.moved(i, by), self.task.to).ok()?, by)))
            else {
                continue;
            };
            for (limit, (new, old)) in limits.iter_mut().zip(plan.room.iter().zip(room)) {
                let factor = (old - new) / by;
                if factor.abs() > 1e-6 {
                    limit.terms.push((i, factor));
                }
            }
        }
        for i in 0..n {
            let less = if i % 3 == 2 { (self.unknowns[i] - self.task.design.radius).clamp(0.0, self.trust) } else { self.trust };
            limits.push(Limit { terms: vec![(i, -1.0)], limit: less });
            limits.push(Limit { terms: vec![(i, 1.0)], limit: self.trust });
        }
        limits
    }

    /// One step. `false`: it does not get any cheaper.
    pub fn step(&mut self) -> bool {
        self.try_step() || {
            self.restart(); // perhaps only the picture was bad
            self.try_step()
        }
    }

    fn try_step(&mut self) -> bool {
        while self.trust > 0.02 {
            let way = [true, false].into_iter().find_map(|back| least(&self.bend, &self.slope, &self.limits(back)));
            let Some((way, _)) = way else { return false };
            let turned: Vec<f64> = self.bend.iter().map(|row| dot(row, &way)).collect();
            let curved = dot(&way, &turned);
            let hoped = -dot(&way, &self.slope) - 0.5 * curved;
            if hoped < 1e-7 * self.best.total() {
                return false;
            }
            let unknowns: Vec<f64> = self.unknowns.iter().zip(&way).map(|(u, w)| u + w).collect();
            let far = way.iter().fold(0.0, |a: f64, b| a.max(b.abs()));
            let curves = self.curves(&unknowns);
            let room = Plan::new(self.task.from, &curves, self.task.to).map_or(0.0, |p| p.room.iter().copied().fold(ROOM, f64::min));
            let layout = if room < 0.6 * ROOM { Err(Trouble::Steep) } else { self.task.lay(&curves, self.spacing, TOLERANCE, self.fine) };
            let Ok(layout) = layout else {
                self.trust = 0.3 * far;
                continue;
            };
            let gained = self.best.total() - layout.total();
            if gained < 0.05 * hoped {
                self.trust = 0.3 * far;
                continue;
            }
            if gained > 0.6 * hoped && far > 0.9 * self.trust {
                self.trust = (2.0 * self.trust).min(40.0);
            } else if gained < 0.2 * hoped {
                self.trust = 0.6 * far;
            }
            (self.best, self.unknowns) = (layout, unknowns);
            let slope = self.slopes();
            // If costs bend downwards along the way, only a part of that is believed, so the picture keeps its lowest point (Powell).
            let change: Vec<f64> = slope.iter().zip(&self.slope).map(|(a, b)| a - b).collect();
            self.slope = slope;
            let along = dot(&way, &change);
            let part = if along < 0.2 * curved { 0.8 * curved / (curved - along) } else { 1.0 };
            let change: Vec<f64> = change.iter().zip(&turned).map(|(c, t)| part * c + (1.0 - part) * t).collect();
            let along = dot(&way, &change);
            for (i, row) in self.bend.iter_mut().enumerate() {
                for (j, value) in row.iter_mut().enumerate() {
                    *value += change[i] * change[j] / along - turned[i] * turned[j] / curved;
                }
            }
            return gained > 1e-6 * self.best.total();
        }
        false
    }

    /// Leaves out a curve if that makes the road cheaper after some steps. `false`: all are needed.
    pub fn simplify(&mut self, steps: usize) -> bool {
        let without = |i: usize| {
            let mut curves = self.best.curves.clone();
            curves.remove(i);
            Refiner::new(self.task, &fit(self.task, curves)?, self.spacing, self.fine).ok()
        };
        let mut others: Vec<Refiner> = (0..self.best.curves.len()).filter_map(without).collect();
        others.sort_by(|a, b| a.best.total().total_cmp(&b.best.total()));
        for mut other in others.into_iter().take(4) {
            for _ in 0..steps {
                if other.best.total() < self.best.total() || !other.step() {
                    break;
                }
            }
            if other.best.total() < self.best.total() {
                *self = other;
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRICES: Prices = Prices { cut: 26.0, fill: 6.5, borrow: 26.0, waste: 10.5, haul: 0.004, yields: 0.92 };

    fn hills() -> Terrain {
        let height = |p: Point| 100.0 + 0.07 * p.y + 18.0 * (p.x * 0.006).sin() * (p.y * 0.005).cos() + 4.0 * (p.x * 0.021 + p.y * 0.013).sin();
        Terrain::new(point(0.0, 0.0), 10.0, 201, 201, height)
    }

    fn task(terrain: &Terrain) -> Task<'_> {
        let design = Design::new(25, false).unwrap();
        Task { terrain, design, prices: PRICES, paving: 800.0, ends: Ends::Gradually, from: point(200.0, 200.0), to: point(1800.0, 1700.0) }
    }

    fn curves() -> Vec<Curve> {
        let curve = |x, y, radius, left| Curve { centre: point(x, y), radius, left, spiral: 41.0 };
        vec![curve(700.0, 900.0, 150.0, false), curve(1100.0, 600.0, 120.0, true), curve(1400.0, 1300.0, 90.0, false)]
    }

    #[test]
    fn the_quick_slope_knows_about_legs_above_each_other() {
        // Up a steep slope and back again: the upper leg would like to be lower than the lower one lets it.
        let slope = Terrain::new(point(0.0, 0.0), 10.0, 201, 201, |p| 100.0 + 0.6 * p.y + 3.0 * (p.x * 0.02).sin());
        let task = Task { from: point(200.0, 600.0), to: point(200.0, 680.0), ..task(&slope) };
        let curves = [Curve { centre: point(900.0, 645.0), radius: 45.0, left: true, spiral: 41.0 }];
        let here = task.lay(&curves, 15.0, 1e-9, 1e5).unwrap();
        let paid = here.profile.certificate.pairs.iter().filter(|p| p.0.max(p.1) > 10.0).count();
        assert!(here.pairs.len() > 20 && paid > 5, "{} {paid}", here.pairs.len());
        let nearly = Nearly::new(&task, &here);
        for what in 0..3 {
            let moved = |by: f64| {
                let c = curves[0];
                let centre = point(c.centre.x + [by, 0.0, 0.0][what], c.centre.y + [0.0, by, 0.0][what]);
                [Curve { centre, radius: c.radius + [0.0, 0.0, by][what], ..c }]
            };
            let real = |by: f64| {
                let plan = Plan::new(task.from, &moved(by), task.to).unwrap();
                task.lay_along(&moved(by), plan, here.poses.len(), 1e-9, 1e5).unwrap().total()
            };
            let slope = |f: &dyn Fn(f64) -> f64| (f(0.05) - f(-0.05)) / 0.1;
            let (exact, quick) = (slope(&real), slope(&|by| nearly.total(&moved(by), 0).unwrap()));
            println!("{what}: {exact:.0} {quick:.0}");
            assert!((exact - quick).abs() < 250.0 + 0.1 * exact.abs(), "{what}: {exact} {quick}");
        }
    }

    #[test]
    fn refining_saves_money_and_leaves_room() {
        let hills = hills();
        let task = task(&hills);
        let mut r = Refiner::new(&task, &curves(), 20.0, 1e6).unwrap();
        let before = r.best.total();
        let mut steps = 0;
        while steps < 60 && r.step() {
            steps += 1;
            assert!(r.best.plan.room.iter().all(|room| *room > 0.5) && r.best.curves.iter().all(|c| c.radius >= task.design.radius));
        }
        println!("{before:.0} to {:.0} in {steps} steps", r.best.total());
        assert!(r.best.total() < 0.8 * before);
        // No curve can be moved a little by itself to save more than a thousandth.
        for i in 0..r.unknowns.len() {
            for by in [-1.0, 1.0] {
                if let Ok(other) = task.lay(&r.moved(i, by), 20.0, TOLERANCE, 1e6) {
                    assert!(other.total() > 0.999 * r.best.total(), "{i} {by}: {} {}", other.total(), r.best.total());
                }
            }
        }
    }

    #[test]
    fn the_quick_slope_is_the_real_one() {
        let hills = hills();
        // As it is, and with a grade that is too gentle for the climb
        for (fine, grade) in [(1e6, 0.1), (1e5, 0.04)] {
            let mut task = task(&hills);
            task.design.grade = grade;
            let here = task.lay(&curves(), 15.0, 1e-9, fine).unwrap();
            assert_eq!(here.profile.over > 1.0, grade < 0.05);
            let nearly = Nearly::new(&task, &here);
            for i in 0..3 {
                for what in 0..3 {
                    let moved = |by: f64| {
                        let mut c = curves();
                        match what {
                            0 => c[i].centre.x += by,
                            1 => c[i].centre.y += by,
                            _ => c[i].radius += by,
                        }
                        c
                    };
                    let plan = |by: f64| Plan::new(task.from, &moved(by), task.to).unwrap();
                    let real = |by: f64| task.lay_along(&moved(by), plan(by), here.poses.len(), 1e-9, fine).unwrap().total();
                    let quick = |by: f64| nearly.total(&moved(by), i).unwrap();
                    let slope = |f: &dyn Fn(f64) -> f64| (f(0.1) - f(-0.1)) / 0.2;
                    let (exact, quick) = (slope(&real), slope(&quick));
                    assert!((exact - quick).abs() < 250.0 + 0.1 * exact.abs(), "curve {i}, {what}: {exact} {quick}");
                }
            }
        }
    }
}
