//! A road between two places: what it costs, and how to make it cheaper by moving its curves.

use crate::corridor::{Cross, cross, sections, stations};
use crate::design::Design;
use crate::plan::{Curve, Misfit, Plan, Point, Pose, point};
use crate::profile::{Limits, Pair, Prices, Problem, Profile};
use crate::search::fit;
use crate::section::Section;
use crate::terrain::Terrain;

/// What is given
pub struct Task<'a> {
    pub terrain: &'a Terrain,
    pub design: Design,
    pub prices: Prices,
    /// What a metre of road costs without its earthworks
    pub paving: f64,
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
    /// What is added where there is hardly anything left between two spirals. Not money, but a way to push them apart
    pub squeezing: f64,
}

/// What it costs to break rules that must hold in the end. As long as a road is still being improved, prices are better than walls: it does
/// not get stuck at them.
#[derive(Clone, Copy, Debug)]
pub struct Strictness {
    /// For each metre of height by which a grade or a curve in the profile is exceeded, or a leg is too high above another
    pub fine: f64,
    /// For straight lines and arcs that come close to vanishing between their spirals
    pub squeeze: f64,
}

pub const STRICT: Strictness = Strictness { fine: f64::INFINITY, squeeze: 0.0 };

impl Layout {
    /// What is to become small
    pub fn total(&self) -> f64 {
        self.cost + self.squeezing + self.profile.fine
    }
}

impl Task<'_> {
    pub fn limits(&self) -> Limits {
        Limits { rise: self.design.grade, fall: self.design.grade, crest: self.design.crest, sag: self.design.sag }
    }

    pub fn problem<'a>(&self, step: f64, sections: &'a [Section], limits: &'a [Limits], pairs: &'a [Pair]) -> Problem<'a> {
        Problem { step, sections, limits, prices: self.prices, start: self.terrain.height(self.from), end: self.terrain.height(self.to), pairs }
    }

    /// The best profile along these curves and what it costs. `spacing`: about how far stations are apart
    pub fn lay(&self, curves: &[Curve], spacing: f64, tolerance: f64, strictness: Strictness) -> Result<Layout, Trouble> {
        let plan = Plan::new(self.from, curves, self.to).map_err(Trouble::Plan)?;
        let count = ((plan.length() / spacing).ceil() as usize).max(4) + 1;
        self.lay_along(curves, plan, count, tolerance, strictness)
    }

    fn lay_along(&self, curves: &[Curve], plan: Plan, count: usize, tolerance: f64, strictness: Strictness) -> Result<Layout, Trouble> {
        let step = plan.length() / (count - 1) as f64;
        let poses = stations(&plan, count, &self.design);
        if poses.iter().any(|p| !self.terrain.contains(p.at)) {
            return Err(Trouble::Outside);
        }
        let pairs = self.pairs(&poses, step);
        let profile = self.profile(&poses, step, &pairs, tolerance, strictness.fine).ok_or(Trouble::Steep)?;
        let squeezing = squeezing(&plan, strictness);
        Ok(Layout { curves: curves.to_vec(), cost: self.paving * plan.length() + profile.cost, plan, poses, step, pairs, profile, squeezing })
    }

    /// The best profile for a line that is given by places `step` apart
    pub fn profile(&self, poses: &[Pose], step: f64, pairs: &[Pair], tolerance: f64, fine: f64) -> Option<Profile> {
        let sections = sections(self.terrain, &self.design, poses);
        let limits = vec![self.limits(); poses.len()];
        self.problem(step, &sections, &limits, pairs).solve_with(tolerance, fine)
    }

    /// How wide the road is with its ditch, and a metre to spare for what a profile that can be built does differently
    fn width(&self) -> f64 {
        let shape = &self.design.shape;
        2.0 * (shape.lane + shape.shoulder) + shape.ditch + 1.0
    }

    /// Legs of a road that climbs in bends lie above each other. For each station, the nearest places on all legs that come later and may be
    /// too close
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

    /// What the earthworks at one place cost for a metre of road, at the prices of a certificate
    fn earthworks(&self, pose: &Pose, z: f64, earth: f64) -> f64 {
        let Cross { areas: (cut, fill), .. } = cross(self.terrain, &self.design, pose, z);
        (self.prices.cut - earth * self.prices.yields) * cut + (self.prices.fill + earth) * fill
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
    /// For each station: the cost of a metre there, and how it changes if the station moves a metre forward
    earthworks: Vec<(f64, f64)>,
}

impl<'a> Nearly<'a> {
    fn new(task: &'a Task<'a>, layout: &'a Layout) -> Nearly<'a> {
        let certificate = &layout.profile.certificate;
        let earthworks = (0..layout.poses.len())
            .map(|i| {
                let (z, earth, by) = (layout.profile.heights[i], certificate.earth[i], 0.25);
                let at = |by: f64| task.earthworks(&layout.plan.watched(i as f64 * layout.step + by, task.design.watched()), z, earth);
                (task.earthworks(&layout.poses[i], z, earth), (at(by) - at(-by)) / (2.0 * by))
            })
            .collect();
        Nearly { task, layout, earthworks }
    }

    /// The same total as in `lay` but for the squeezing and for what does not depend on the curves, for curves of which only one, `which`, is slightly different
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
        for (i, (old, z)) in layout.poses.iter().zip(&layout.profile.heights).enumerate() {
            let station = i as f64 * step;
            let share = if i == 0 || i == count - 1 { 0.5 * step } else { step };
            if station >= first && station <= last {
                let pose = plan.watched(station, task.design.watched());
                sum += share * task.earthworks(&pose, *z, certificate.earth[i]);
                poses.push(pose);
            } else {
                let longer = if station > last { plan.length() - layout.plan.length() } else { 0.0 };
                let slides = station - longer - i as f64 * layout.step;
                let (cost, slope) = self.earthworks[i];
                sum += share * (cost + slope * slides);
                poses.push(Pose { at: old.at + Point::direction(old.angle) * slides, ..*old });
            }
        }
        let limits = task.limits();
        let total = |v: &[f64]| v.iter().sum::<f64>();
        // A longer road may climb and bend more, but earth has further to go.
        sum -= step * (total(&certificate.rise) * limits.rise + total(&certificate.fall) * limits.fall);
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

/// Rises without limit where a straight line or an arc vanishes, and is 0 where it has 20 metres or more.
fn squeezing(plan: &Plan, strictness: Strictness) -> f64 {
    let one = |room: f64| if room < 20.0 { (1.0 - room / 20.0).powi(2) / (room / 20.0).max(1e-9) } else { 0.0 };
    if strictness.squeeze > 0.0 { strictness.squeeze * plan.room.iter().map(|r| one(*r)).sum::<f64>() } else { 0.0 }
}

/// Moves the curves of a road so that it becomes cheaper, one step after the other (a quasi-Newton method, BFGS).
pub struct Refiner<'a> {
    pub task: &'a Task<'a>,
    pub best: Layout,
    spacing: f64,
    strictness: Strictness,
    unknowns: Vec<f64>,
    slope: Vec<f64>,
    /// An estimate of the inverse of the matrix of second derivatives
    inverse: Vec<Vec<f64>>,
}

const TOLERANCE: f64 = 1e-6;
/// The unknown that stands for a radius is the root of what it has above the least, so nothing has to be forbidden.
const LOOSE: f64 = 5.0;

impl<'a> Refiner<'a> {
    pub fn new(task: &'a Task<'a>, curves: &[Curve], spacing: f64, strictness: Strictness) -> Result<Refiner<'a>, Trouble> {
        let best = task.lay(curves, spacing, TOLERANCE, strictness)?;
        let least = task.design.radius;
        let unknowns: Vec<f64> =
            curves.iter().flat_map(|c| [c.centre.x, c.centre.y, (LOOSE * (c.radius - least).max(0.0)).sqrt().max(1.0)]).collect();
        let mut refiner = Refiner { task, best, spacing, strictness, unknowns, slope: Vec::new(), inverse: Vec::new() };
        refiner.best = task.lay(&refiner.curves(&refiner.unknowns), spacing, TOLERANCE, strictness)?;
        refiner.restart();
        Ok(refiner)
    }

    /// Goes on from here with other prices for broken rules.
    pub fn stricter(&mut self, strictness: Strictness) {
        if let Ok(best) = self.task.lay(&self.best.curves, self.spacing, TOLERANCE, strictness) {
            (self.best, self.strictness) = (best, strictness);
            self.restart();
        }
    }

    fn restart(&mut self) {
        self.slope = self.slopes();
        let steep = self.slope.iter().map(|s| s * s).sum::<f64>().sqrt().max(1e-9);
        // The first step moves everything together by about 5 metres.
        let n = self.unknowns.len();
        self.inverse = (0..n).map(|i| (0..n).map(|j| if i == j { 5.0 / steep } else { 0.0 }).collect()).collect();
    }

    fn curves(&self, unknowns: &[f64]) -> Vec<Curve> {
        let with = |(c, u): (&Curve, &[f64])| Curve { centre: point(u[0], u[1]), radius: self.task.design.radius + u[2] * u[2] / LOOSE, ..*c };
        self.best.curves.iter().zip(unknowns.chunks(3)).map(with).collect()
    }

    fn slopes(&self) -> Vec<f64> {
        let moved = |i: usize, by: f64| {
            let mut unknowns = self.unknowns.clone();
            unknowns[i] += by;
            self.curves(&unknowns)
        };
        // Squeezing rises steeply, but only the plan is needed for it, so a tiny step is no problem.
        let squeezed = |i: usize, by: f64| {
            let plan = Plan::new(self.task.from, &moved(i, by), self.task.to);
            plan.map_or(self.best.squeezing, |plan| squeezing(&plan, self.strictness))
        };
        let quick = Nearly::new(self.task, &self.best);
        let nearly = |i: usize, by: f64| quick.total(&moved(i, by), i / 3);
        let here = quick.total(&self.best.curves, 0).unwrap_or(self.best.total());
        let (small, tiny) = (0.05, 1e-5);
        (0..self.unknowns.len())
            .map(|i| {
                let slope = match nearly(i, small) {
                    Some(there) => (there - here) / small,
                    None => nearly(i, -small).map_or(0.0, |there| (here - there) / small),
                };
                slope + (squeezed(i, tiny) - squeezed(i, -tiny)) / (2.0 * tiny)
            })
            .collect()
    }

    /// One step. `false`: it does not get any cheaper.
    pub fn step(&mut self) -> bool {
        self.try_step() || {
            self.restart(); // perhaps only the estimate was bad
            self.try_step()
        }
    }

    fn try_step(&mut self) -> bool {
        let n = self.unknowns.len();
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let mut way: Vec<f64> = self.inverse.iter().map(|row| -dot(row, &self.slope)).collect();
        let far = way.iter().fold(0.0_f64, |m, w| m.max(w.abs()));
        if far > 40.0 {
            way.iter_mut().for_each(|w| *w *= 40.0 / far);
        }
        let falls = dot(&way, &self.slope);
        if falls >= 0.0 {
            return false;
        }
        let mut length = 1.0;
        for _ in 0..12 {
            let unknowns: Vec<f64> = self.unknowns.iter().zip(&way).map(|(u, w)| u + length * w).collect();
            if let Ok(layout) = self.task.lay(&self.curves(&unknowns), self.spacing, TOLERANCE, self.strictness)
                && layout.total() < self.best.total() + 1e-4 * length * falls
            {
                let gained = self.best.total() - layout.total();
                let moved: Vec<f64> = way.iter().map(|w| length * w).collect();
                (self.best, self.unknowns) = (layout, unknowns);
                let slope = self.slopes();
                let change: Vec<f64> = slope.iter().zip(&self.slope).map(|(a, b)| a - b).collect();
                self.slope = slope;
                let along = dot(&moved, &change);
                if along > 1e-9 {
                    let turned: Vec<f64> = self.inverse.iter().map(|row| dot(row, &change)).collect();
                    let factor = (along + dot(&change, &turned)) / (along * along);
                    for i in 0..n {
                        for j in 0..n {
                            self.inverse[i][j] += factor * moved[i] * moved[j] - (turned[i] * moved[j] + moved[i] * turned[j]) / along;
                        }
                    }
                }
                return gained > 1e-6 * self.best.total();
            }
            length *= 0.4;
        }
        false
    }

    /// Leaves out a curve if that makes the road cheaper after some steps. `false`: all are needed.
    pub fn simplify(&mut self, steps: usize) -> bool {
        let without = |i: usize| {
            let mut curves = self.best.curves.clone();
            curves.remove(i);
            Refiner::new(self.task, &fit(self.task, curves)?, self.spacing, self.strictness).ok()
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
        Task { terrain, design, prices: PRICES, paving: 800.0, from: point(200.0, 200.0), to: point(1800.0, 1700.0) }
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
        let strictness = Strictness { fine: 1e5, squeeze: 0.0 };
        let here = task.lay(&curves, 15.0, 1e-9, strictness).unwrap();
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
                task.lay_along(&moved(by), plan, here.poses.len(), 1e-9, strictness).unwrap().total()
            };
            let slope = |f: &dyn Fn(f64) -> f64| (f(0.05) - f(-0.05)) / 0.1;
            let (exact, quick) = (slope(&real), slope(&|by| nearly.total(&moved(by), 0).unwrap()));
            println!("{what}: {exact:.0} {quick:.0}");
            assert!((exact - quick).abs() < 250.0 + 0.1 * exact.abs(), "{what}: {exact} {quick}");
        }
    }

    #[test]
    fn the_quick_slope_is_the_real_one() {
        let hills = hills();
        // As it is, and with a grade that is too gentle for the climb
        for (fine, grade) in [(f64::INFINITY, 0.1), (1e5, 0.04)] {
            let mut task = task(&hills);
            task.design.grade = grade;
            let strictness = Strictness { fine, squeeze: 1e4 };
            let here = task.lay(&curves(), 15.0, 1e-9, strictness).unwrap();
            assert_eq!(here.profile.over > 1.0, fine.is_finite());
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
                    let real = |by: f64| task.lay_along(&moved(by), plan(by), here.poses.len(), 1e-9, strictness).unwrap().total();
                    let quick = |by: f64| nearly.total(&moved(by), i).unwrap() + squeezing(&plan(by), strictness);
                    let slope = |f: &dyn Fn(f64) -> f64| (f(0.1) - f(-0.1)) / 0.2;
                    let (exact, quick) = (slope(&real), slope(&quick));
                    assert!((exact - quick).abs() < 250.0 + 0.1 * exact.abs(), "curve {i}, {what}: {exact} {quick}");
                }
            }
        }
    }
}
