//! The whole way from two places on a map to a finished road: find some lines, move the curves of the best ones until nothing helps any more,
//! and give each a profile that can be built. The command line and the web page both do it with this.

pub mod page;
mod report;
mod site;

pub use report::{Report, read_curves, report};
pub use site::Site;

use road::check::{Finding, Finished, Road, SPACING};
use road::corridor::{Ends, cross, section_around, sections};
use road::design::Design;
use road::grades::{Grades, Rules, build, polish};
use road::layout::{Layout, Refiner, Task};
use road::plan::{Curve, Plan, Point, Pose, along};
use road::profile::{Limits, Prices, Profile};
use road::proof::Proof;
use road::search::{Search, fit};
use road::section::Section;
use road::terrain::Terrain;

/// In dollars per cubic metre, and for hauling per cubic metre and metre. docs/research.md says where they come from.
pub const PRICES: Prices = Prices { cut: 26.0, fill: 6.5, borrow: 26.0, waste: 10.5, haul: 0.004, yields: 0.92 };
/// In dollars per metre of road
pub const PAVING: f64 = 800.0;
/// The distance between stations: while the line is moved, while the profile is found, and at last the same as when the road is checked
const COARSE: f64 = 20.0;
const MIDDLE: f64 = 10.0;
const FINE: f64 = SPACING;
/// While a road is still being improved, breaking a rule by a metre costs as much as so many metres of road.
const FINES: [f64; 3] = [150.0, 500.0, 1500.0];
/// How searches can differ: how directly they head for the end, and which part of the allowed grade they use
pub const WAYS: [(f64, f64); 8] = [(1.5, 0.95), (1.5, 0.85), (1.2, 0.95), (1.2, 0.85), (1.5, 0.75), (1.1, 0.9), (2.0, 0.9), (1.3, 0.8)];

/// What happens on the way
pub enum News<'a> {
    /// A line was found, and it looked like this much to the search.
    Found(&'a Layout, f64),
    /// A curve was moved or left out, and the road got cheaper.
    Better(&'a Layout),
    /// From here on, broken rules cost more.
    Stricter(&'a Layout),
    Finished(&'a Built),
    GivenUp(&'a str),
}

/// A finished road with what it costs
pub struct Built {
    pub road: Road,
    pub layout: Layout,
    /// What its earthworks cost with the profile that can be built
    pub earthworks: f64,
    pub findings: Vec<Finding>,
    /// No profile along this line that obeys the rules has cheaper earthworks than the bound in this, on the ground itself.
    pub proof: Proof,
}

impl Built {
    /// Rules that it must obey and does not
    pub fn broken(&self) -> usize {
        self.findings.iter().filter(|f| f.must && !f.kept).count()
    }

    pub fn cost(&self, paving: f64) -> f64 {
        paving * self.layout.plan.length() + self.earthworks
    }

    /// By which share the earthworks are dearer than the bound. `None` where that would say nothing: the bound is about roads that keep the rules,
    /// and where it is less than a dollar for each metre there is next to nothing to dig.
    pub fn above(&self) -> Option<f64> {
        let bound = self.proof.bound;
        (self.broken() == 0 && bound >= self.layout.plan.length()).then(|| self.earthworks / bound - 1.0)
    }
}

/// `None`: there are no rules for this speed.
pub fn task<'a>(site: &Site, terrain: &'a Terrain, from: Point, to: Point, speed: u32) -> Option<Task<'a>> {
    Some(Task { terrain, design: Design::new(speed, site.icy)?, prices: PRICES, paving: PAVING, ends: Ends::Exactly, from, to })
}

/// While the line is moved, grades and curves keep a little in reserve for the profile that can be built, and nothing jumps.
fn careful<'a>(task: &Task<'a>) -> Task<'a> {
    Task { design: task.design.gentler(0.97), ends: Ends::Gradually, ..*task }
}

/// Looks for some lines, each time somewhere else, and says what they would cost.
pub fn find(task: &Task, way: usize, lines: usize, tell: &dyn Fn(News)) -> Vec<(f64, Vec<Curve>)> {
    let mut search = Search::new(task);
    (search.haste, search.gentler) = WAYS[way % WAYS.len()];
    let mut found = Vec::new();
    for _ in 0..lines {
        let Some(curves) = search.run() else { break };
        if let Ok(layout) = careful(task).lay(&curves, COARSE, 1e-5, FINES[0] * task.paving) {
            tell(News::Found(&layout, search.found));
            found.push((layout.total(), curves));
        }
    }
    found
}

/// Moves the curves until that no longer helps, while broken rules become dearer and dearer.
pub fn refine(task: &Task, curves: Vec<Curve>, tell: &dyn Fn(News)) -> Option<Vec<Curve>> {
    let careful = careful(task);
    // Curves that nearly fit together are moved until they do. Those of an earlier road do already.
    let fits = Plan::new(task.from, &curves, task.to).is_ok_and(|plan| plan.room.iter().all(|r| *r > 0.5));
    let curves = if fits { curves } else { fit(&careful, curves)? };
    let mut r = Refiner::new(&careful, &curves, COARSE, FINES[0] * task.paving).ok()?;
    for fine in FINES {
        r.stricter(fine * task.paving);
        tell(News::Stricter(&r.best));
        loop {
            for _ in 0..80 {
                let goes_on = r.step();
                tell(News::Better(&r.best));
                if !goes_on {
                    break;
                }
            }
            if !r.simplify(6) {
                break;
            }
            tell(News::Better(&r.best));
        }
        if r.best.profile.over < 1e-6 {
            break; // Where nothing is broken, dearer fines change nothing.
        }
    }
    tell(News::Stricter(&r.best));
    Some(r.best.curves)
}

/// Finds the profile for these curves, first the best of all and then one of grades and parabolas, and checks the road.
pub fn finish(task: &Task, curves: &[Curve], tell: &dyn Fn(News)) -> Option<Built> {
    let d = &task.design;
    let rules = Rules { grade: d.grade, crest: d.crest, sag: d.sag, shortest: d.shortest, worth: 6.0 * task.paving };
    // Which curves the profile gets is found out with fewer stations. Then they are moved to where they are best with all of them.
    let mut grades: Option<Grades> = None;
    for spacing in [MIDDLE, FINE] {
        // If no profile obeys all rules, there is one that breaks them a little, and the check says so.
        let lay = |fine: f64| task.lay(curves, spacing, 1e-6, fine);
        let Ok(layout) = lay(f64::INFINITY).or_else(|_| lay(10.0 * FINES[2] * task.paving)) else { break };
        let sections = sections(task.terrain, d, &layout.poses, task.ends);
        let limits = task.limits(&layout.poses, &sections);
        let problem = task.problem(layout.step, &sections, &limits, &layout.pairs);
        let Some(rough) = &grades else {
            grades = build(&problem, rules, &layout.profile.heights, 1e9);
            if grades.is_none() {
                break;
            }
            continue;
        };
        let judge = |grades: Grades| {
            // What it costs is measured on the ground itself, not in the tables that the search for the profile uses.
            let earthworks = problem.cost_of(&areas(task, &layout.poses, &grades.heights(sections.len())));
            let road = Road { design: d.clone(), plan: layout.plan.clone(), grades };
            let findings = Finished::new(&road, task.terrain).check();
            let broken = findings.iter().filter(|f| f.must && !f.kept).count();
            (broken, earthworks, road, findings)
        };
        // Where the banking changes on a crest, the lane bends a little more than the profile says, and may hide something from a driver. Then
        // crests become gentler.
        let mut best = None;
        for gentler in [1.0, 0.92, 0.84] {
            let rules = Rules { crest: gentler * rules.crest, ..rules };
            let Some(mut now) = polish(&problem, rules, rough, 1e9).map(judge) else { break };
            // On steep ground a slope that just reaches a bump saves much. The tables, being convex, cannot show that for all heights at once. So
            // they are made anew for the heights around the road, closer and closer.
            for by in [6.0, 3.0, 1.5, 0.75] {
                let heights = now.2.grades.heights(sections.len());
                let around = |(pose, z): (&Pose, &f64)| section_around(task.terrain, d, pose, *z, by);
                let near: Vec<Section> = layout.poses.iter().zip(&heights).map(around).collect();
                let closer = |(l, z): (&Limits, &f64)| Limits { lowest: l.lowest.max(z - by), highest: l.highest.min(z + by), ..*l };
                let limits: Vec<Limits> = limits.iter().zip(&heights).map(closer).collect();
                let problem = task.problem(layout.step, &near, &limits, &layout.pairs);
                if let Some(next) = polish(&problem, rules, &now.2.grades, 1e9).map(judge)
                    && (next.0, next.1) < (now.0, now.1)
                {
                    now = next;
                }
            }
            if best.as_ref().is_none_or(|b: &(usize, f64, Road, Vec<Finding>)| now.0 < b.0) {
                best = Some(now);
            }
            if best.as_ref().is_some_and(|b| b.0 == 0) {
                break;
            }
        }
        let Some((_, earthworks, road, findings)) = best else { break };
        let built = Built { findings, road, proof: task.proven(&layout), layout, earthworks };
        tell(News::Finished(&built));
        return Some(built);
    }
    tell(News::GivenUp("found no profile"));
    None
}

/// Cut and fill at each station, straight from the ground
pub fn areas(task: &Task, poses: &[Pose], heights: &[f64]) -> Vec<(f64, f64)> {
    poses.iter().zip(heights).map(|(pose, z)| cross(task.terrain, &task.design, pose, *z).areas).collect()
}

/// The line of a road that is there already, with the best profile that it could have
pub struct Today {
    pub poses: Vec<Pose>,
    pub step: f64,
    pub profile: Profile,
    pub earthworks: f64,
}

impl Today {
    pub fn new(task: &Task, line: &[Point]) -> Option<Today> {
        let (poses, step) = along(line, FINE, task.design.watched());
        let pairs = task.pairs(&poses, step);
        let profile = task.profile(&poses, step, &pairs, 1e-5, 1500.0 * task.paving)?;
        let sections = sections(task.terrain, &task.design, &poses, task.ends);
        let limits = task.limits(&poses, &sections);
        let earthworks = task.problem(step, &sections, &limits, &pairs).cost_of(&areas(task, &poses, &profile.heights));
        Some(Today { poses, step, profile, earthworks })
    }

    pub fn length(&self) -> f64 {
        self.step * (self.poses.len() - 1) as f64
    }

    /// The radius of its sharpest curve, about
    pub fn sharpest(&self) -> f64 {
        1.0 / self.poses.iter().map(|p| p.curvature.abs()).fold(1e-9, f64::max)
    }

    /// How many of its curves are sharper than this. Where the line goes on to turn the same way, it is still the same curve.
    pub fn sharper(&self, radius: f64) -> usize {
        let mut count = 0;
        let mut turning = 0.0;
        for p in &self.poses {
            if p.curvature * turning <= 0.0 {
                turning = 0.0;
            }
            if turning == 0.0 && p.curvature.abs() > 1.0 / radius {
                (count, turning) = (count + 1, p.curvature.signum());
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use road::plan::point;

    fn given<'a>(terrain: &'a Terrain, to: Point) -> Task<'a> {
        Task { terrain, design: Design::new(25, false).unwrap(), prices: PRICES, paving: PAVING, ends: Ends::Exactly, from: point(300.0, 500.0), to }
    }

    #[test]
    fn how_far_above_the_least_is_said_only_where_it_means_something() {
        let built = |height: fn(Point) -> f64, to: Point| {
            let terrain = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, height);
            finish(&given(&terrain, to), &[], &|_| ()).unwrap()
        };
        // Level, and evenly uphill: nothing has to be dug, and rounding must not make it less than nothing.
        for height in [|_| 50.0, |p: Point| 50.0 + 0.03 * p.x] {
            let road = built(height, point(700.0, 500.0));
            assert!(road.broken() == 0 && road.above().is_none() && road.proof.bound.to_bits() == 0, "{}", road.proof.bound);
        }
        // Over a hill
        let road = built(|p| 50.0 + 8.0 * (p.x * 0.02).sin(), point(700.0, 500.0));
        assert!(road.broken() == 0 && (0.0..0.5).contains(&road.above().unwrap()), "{:?}", road.above());
        // 12 m up on a way of 20 m: no road can do that by the rules, so the bound has nothing to do with this one.
        let road = built(|p| 50.0 + 0.6 * p.x, point(320.0, 500.0));
        assert!(road.broken() > 0 && road.above().is_none());
    }

    #[test]
    fn curves_that_are_too_sharp_are_counted() {
        let level = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |_| 50.0);
        // Straight on for 100 m each, and between that a quarter to the left with 30 m, one to the right with 90 m and one to the left with 35 m
        let (mut at, mut angle) = (point(300.0, 500.0), 0.0_f64);
        let mut line = vec![at];
        for turn in [1.0_f64 / 30.0, -1.0 / 90.0, 1.0 / 35.0] {
            line.push(at + Point::direction(angle) * 100.0);
            at = line[line.len() - 1];
            let steps = 30;
            let each = 0.5 * std::f64::consts::PI / f64::from(steps);
            for _ in 0..steps {
                angle += 0.5 * each * turn.signum();
                at = at + Point::direction(angle) * (each / turn.abs());
                angle += 0.5 * each * turn.signum();
                line.push(at);
            }
        }
        line.push(at + Point::direction(angle) * 100.0);
        let task = given(&level, line[line.len() - 1]);
        let today = Today::new(&task, &line).unwrap();
        assert_eq!([25.0, task.design.radius, 120.0].map(|r| today.sharper(r)), [0, 2, 3]);
    }
}
