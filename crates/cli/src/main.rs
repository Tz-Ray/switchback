//! Lays out a road over real terrain.

mod output;
mod site;

use road::check::{Finished, Road};
use road::corridor::{cross, sections};
use road::design::Design;
use road::grades::{Rules, build};
use road::layout::{Layout, Refiner, Task};
use road::plan::{Curve, along};
use road::profile::Prices;
use road::search::{Search, fit};
use std::path::PathBuf;
use std::time::Instant;

/// In dollars per cubic metre, and for hauling per cubic metre and metre. docs/research.md says where they come from.
const PRICES: Prices = Prices { cut: 26.0, fill: 6.5, borrow: 26.0, waste: 10.5, haul: 0.004, yields: 0.92 };
/// In dollars per metre of road
const PAVING: f64 = 800.0;
/// The distance between stations, first while the line is moved and then for the final profile
const COARSE: f64 = 20.0;
const FINE: f64 = 10.0;

const HELP: &str = "switchback SITE.json [options]

Lays out the cheapest road it can find between the ends of the road of today, and checks it against the design manual.

  --out FOLDER    where to write road.json and road.xml (LandXML); without it, nothing is written
  --searches N    how many different searches to begin with (4); each finds two lines
  --tries N       how many of the best of these lines are worked out (4)
  --speed MPH     the design speed (as the site says)
  --quiet         only the result";

/// How the searches differ: how directly they head for the end, and which part of the allowed grade they use
const WAYS: [(f64, f64); 8] = [(1.5, 0.95), (1.5, 0.85), (1.2, 0.95), (1.2, 0.85), (1.5, 0.75), (1.1, 0.9), (2.0, 0.9), (1.3, 0.8)];

struct Options {
    site: PathBuf,
    out: Option<PathBuf>,
    searches: usize,
    tries: usize,
    speed: Option<u32>,
    quiet: bool,
}

fn options() -> Result<Options, String> {
    let mut o = Options { site: PathBuf::new(), out: None, searches: 4, tries: 4, speed: None, quiet: false };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        let number = |text: String| text.parse::<u32>().map_err(|_| format!("{arg}: {text} is not a number"));
        match arg.as_str() {
            "--out" => o.out = Some(value()?.into()),
            "--searches" => o.searches = number(value()?)?.clamp(1, WAYS.len() as u32) as usize,
            "--tries" => o.tries = number(value()?)?.max(1) as usize,
            "--speed" => o.speed = Some(number(value()?)?),
            "--quiet" => o.quiet = true,
            "--help" | "-h" => return Err(HELP.into()),
            other if other.starts_with('-') || !o.site.as_os_str().is_empty() => return Err(format!("what is {other}?\n\n{HELP}")),
            other => o.site = other.into(),
        }
    }
    if o.site.as_os_str().is_empty() { Err(HELP.into()) } else { Ok(o) }
}

/// A finished road with what it costs
pub struct Built {
    pub road: Road,
    pub layout: Layout,
    /// What its earthworks cost with the profile that can be built
    pub earthworks: f64,
    /// By how much it breaks the rules that it must obey
    pub broken: usize,
}

struct Talk {
    quiet: bool,
    begun: Instant,
}

impl Talk {
    fn say(&self, which: usize, what: &str) {
        if !self.quiet {
            eprintln!("{:6.0} s, {}: {what}", self.begun.elapsed().as_secs_f64(), which + 1);
        }
    }
}

fn describe(l: &Layout) -> String {
    let over = if l.profile.over > 1e-3 { format!(", {:.1} m too steep or too close", l.profile.over) } else { String::new() };
    format!("{:.0} m, {} curves, {:.2} million{over}", l.plan.length(), l.curves.len(), l.cost / 1e6)
}

/// While a road is still being improved, breaking a rule by a metre costs as much as so many metres of road.
const FINES: [f64; 3] = [150.0, 500.0, 1500.0];

/// Moves the curves until that no longer helps, while broken rules become dearer and dearer.
fn refine(task: &Task, curves: Vec<Curve>, talk: &dyn Fn(&str)) -> Option<Vec<Curve>> {
    let mut r = Refiner::new(task, &fit(task, curves)?, COARSE, FINES[0] * PAVING).ok()?;
    talk(&describe(&r.best));
    for fine in FINES {
        r.stricter(fine * PAVING);
        loop {
            for _ in 0..80 {
                if !r.step() {
                    break;
                }
            }
            if !r.simplify(6) {
                break;
            }
        }
        talk(&describe(&r.best));
    }
    Some(r.best.curves)
}

fn finish(task: &Task, curves: &[Curve], talk: &dyn Fn(&str)) -> Option<Built> {
    let layout = match task.lay(curves, FINE, 1e-6, f64::INFINITY) {
        Ok(layout) => layout,
        Err(trouble) => {
            talk(&format!("given up: {trouble:?}"));
            return None;
        }
    };
    let d = &task.design;
    let sections = sections(task.terrain, d, &layout.poses);
    let limits = task.limits(&layout.poses, &sections);
    let problem = task.problem(layout.step, &sections, &limits, &layout.pairs);
    let rules = Rules { grade: d.grade, crest: d.crest, sag: d.sag, shortest: d.shortest, worth: 6.0 * task.paving };
    let Some(grades) = build(&problem, rules, &layout.profile.heights, 1e9) else {
        talk("given up: no profile that can be built");
        return None;
    };
    let heights = grades.heights(sections.len());
    let told = problem.cost(&heights);
    let earthworks = problem.cost_of(&areas(task, &layout.poses, &heights));
    let road = Road { design: d.clone(), plan: layout.plan.clone(), grades };
    let findings = Finished::new(&road, task.terrain).check();
    let broken: Vec<&str> = findings.iter().filter(|f| f.must && !f.kept).map(|f| f.what).collect();
    let cost = task.paving * layout.plan.length() + earthworks;
    let over = 100.0 * (earthworks / layout.profile.bound - 1.0);
    let parabolas = road.grades.vertices.len();
    talk(&format!(
        "{:.2} million with {parabolas} parabolas, whose earthworks are {over:.1} % above the least (the tables say {:.2} million); broken: {broken:?}",
        cost / 1e6,
        told / 1e6
    ));
    Some(Built { broken: broken.len(), road, layout, earthworks })
}

fn run() -> Result<(), String> {
    let o = options()?;
    let (site, terrain) = site::Site::read(&o.site)?;
    let speed = o.speed.unwrap_or(site.speed);
    let design = Design::new(speed, site.icy).ok_or(format!("there are no rules for {speed} mph, only for 25, 30, ... 60"))?;
    let today = site.road();
    let task = Task { terrain: &terrain, design, prices: PRICES, paving: PAVING, from: today[0], to: today[today.len() - 1] };
    // While the line is moved, grades and curves keep a little in reserve for the profile that can be built.
    let careful = Task { design: task.design.gentler(0.97), ..task };
    let talk = Talk { quiet: o.quiet, begun: Instant::now() };
    let look = |which: usize| {
        let (haste, gentler) = WAYS[which];
        let mut search = Search::new(&task);
        (search.haste, search.gentler) = (haste, gentler);
        let mut found = Vec::new();
        // The second time it looks somewhere else.
        for _ in 0..2 {
            let Some(curves) = search.run() else { break };
            if let Ok(layout) = careful.lay(&curves, COARSE, 1e-5, FINES[0] * PAVING) {
                talk.say(which, &format!("found {} (it looked like {:.2})", describe(&layout), search.found / 1e6));
                found.push((layout.total(), curves));
            }
        }
        found
    };
    let mut lines: Vec<(f64, Vec<Curve>)> = std::thread::scope(|s| {
        let look = &look;
        let all: Vec<_> = (0..o.searches).map(|i| s.spawn(move || look(i))).collect();
        all.into_iter().filter_map(|t| t.join().ok()).flatten().collect()
    });
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.truncate(o.tries);
    let one = |which: usize, curves: &[Curve]| {
        let say = |what: &str| talk.say(which, what);
        finish(&task, &refine(&careful, curves.to_vec(), &say)?, &say)
    };
    let mut results: Vec<Built> = std::thread::scope(|s| {
        let one = &one;
        let all: Vec<_> = lines.iter().enumerate().map(|(i, (_, curves))| s.spawn(move || one(i, curves))).collect();
        all.into_iter().filter_map(|t| t.join().ok().flatten()).collect()
    });
    let cost = |r: &Built| PAVING * r.layout.plan.length() + r.earthworks;
    results.sort_by(|a, b| a.broken.cmp(&b.broken).then(cost(a).total_cmp(&cost(b))));
    let best = results.first().ok_or("found no road between these places for this speed")?;
    output::report(&site, &task, best, &today, o.out.as_deref())
}

/// Cut and fill at each station, straight from the ground
pub fn areas(task: &Task, poses: &[road::plan::Pose], heights: &[f64]) -> Vec<(f64, f64)> {
    poses.iter().zip(heights).map(|(pose, z)| cross(task.terrain, &task.design, pose, *z).areas).collect()
}

/// The road of today with the best profile that the ground offers it: its places, their distance, and what it costs
pub fn road_of_today(task: &Task, today: &[road::plan::Point]) -> Option<(Vec<road::plan::Pose>, f64, road::profile::Profile)> {
    let (poses, step) = along(today, FINE, task.design.watched());
    let profile = task.profile(&poses, step, &task.pairs(&poses, step), 1e-5, 1500.0 * PAVING)?;
    Some((poses, step, profile))
}

fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
