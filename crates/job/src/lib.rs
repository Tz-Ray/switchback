//! The whole way from two places on a map to a finished road: find some lines, move the curves of the best ones until nothing helps any more,
//! and give each a profile that can be built. The command line and the web page both do it with this.

mod report;
mod site;

pub use report::{Report, report};
pub use site::Site;

use road::check::{Finding, Finished, Road};
use road::corridor::{Ends, cross, sections};
use road::design::Design;
use road::grades::{Rules, build};
use road::layout::{Layout, Refiner, Task};
use road::plan::{Curve, Point, Pose, along};
use road::profile::{Prices, Profile};
use road::search::{Search, fit};
use road::terrain::Terrain;

/// In dollars per cubic metre, and for hauling per cubic metre and metre. docs/research.md says where they come from.
pub const PRICES: Prices = Prices { cut: 26.0, fill: 6.5, borrow: 26.0, waste: 10.5, haul: 0.004, yields: 0.92 };
/// In dollars per metre of road
pub const PAVING: f64 = 800.0;
/// The distance between stations, first while the line is moved and then for the final profile
const COARSE: f64 = 20.0;
const FINE: f64 = 10.0;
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
}

impl Built {
    /// Rules that it must obey and does not
    pub fn broken(&self) -> usize {
        self.findings.iter().filter(|f| f.must && !f.kept).count()
    }

    pub fn cost(&self, paving: f64) -> f64 {
        paving * self.layout.plan.length() + self.earthworks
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
    let mut r = Refiner::new(&careful, &fit(&careful, curves)?, COARSE, FINES[0] * task.paving).ok()?;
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
    }
    tell(News::Stricter(&r.best));
    Some(r.best.curves)
}

/// Finds the profile for these curves, first the best of all and then one of grades and parabolas, and checks the road.
pub fn finish(task: &Task, curves: &[Curve], tell: &dyn Fn(News)) -> Option<Built> {
    let Ok(layout) = task.lay(curves, FINE, 1e-6, f64::INFINITY) else {
        tell(News::GivenUp("no profile obeys all rules"));
        return None;
    };
    let d = &task.design;
    let sections = sections(task.terrain, d, &layout.poses, task.ends);
    let limits = task.limits(&layout.poses, &sections);
    let problem = task.problem(layout.step, &sections, &limits, &layout.pairs);
    let rules = Rules { grade: d.grade, crest: d.crest, sag: d.sag, shortest: d.shortest, worth: 6.0 * task.paving };
    let Some(grades) = build(&problem, rules, &layout.profile.heights, 1e9) else {
        tell(News::GivenUp("no profile of grades and parabolas obeys all rules"));
        return None;
    };
    // What it costs is measured on the ground itself, not in the tables that the search for the profile uses.
    let earthworks = problem.cost_of(&areas(task, &layout.poses, &grades.heights(sections.len())));
    let road = Road { design: d.clone(), plan: layout.plan.clone(), grades };
    let findings = Finished::new(&road, task.terrain).check();
    let built = Built { findings, road, layout, earthworks };
    tell(News::Finished(&built));
    Some(built)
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
}
