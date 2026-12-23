//! Everything about a finished road, as data.

use crate::{Built, Site, Today, areas};
use road::check::Finished;
use road::corridor::sections;
use road::layout::Task;
use road::plan::{Curve, point};
use serde_json::{Value, json};

pub struct Report {
    /// Cubic metres
    pub cut: f64,
    pub fill: f64,
    pub brought: f64,
    pub taken: f64,
    /// Cubic metres times metres
    pub carried: f64,
    /// The part of the road where one could overtake
    pub overtaking: f64,
    pub all: Value,
}

/// The curves of a road in the form that `report` gives them
pub fn read_curves(text: &[u8]) -> Result<Vec<Curve>, String> {
    #[derive(serde::Deserialize)]
    struct One {
        centre: [f64; 2],
        radius: f64,
        left: bool,
        spiral: f64,
    }
    #[derive(serde::Deserialize)]
    struct Road {
        curves: Vec<One>,
    }
    let road: Road = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    let curve = |c: &One| Curve { centre: point(c.centre[0], c.centre[1]), radius: c.radius, left: c.left, spiral: c.spiral };
    Ok(road.curves.iter().map(curve).collect())
}

fn round(values: &[f64], digits: i32) -> Vec<f64> {
    let by = 10.0_f64.powi(digits);
    values.iter().map(|v| (v * by).round() / by).collect()
}

pub fn report(site: &Site, task: &Task, built: &Built, today: Option<&Today>) -> Report {
    let (road, layout) = (&built.road, &built.layout);
    let sections = sections(task.terrain, &task.design, &layout.poses, task.ends);
    let limits = task.limits(&layout.poses, &sections);
    let problem = task.problem(layout.step, &sections, &limits, &layout.pairs);
    let heights = road.grades.heights(sections.len());
    let areas = areas(task, &layout.poses, &heights);
    let share = |i: usize| if i == 0 || i + 1 == sections.len() { 0.5 * layout.step } else { layout.step };
    let volume = |of: &dyn Fn(usize) -> f64| (0..sections.len()).map(|i| share(i) * of(i)).sum::<f64>();
    let (cut, fill) = (volume(&|i| areas[i].0), volume(&|i| areas[i].1));
    let moves = problem.moves(&problem.need(&areas));
    let brought: f64 = moves.outside.iter().map(|o| o.max(0.0)).sum();
    let taken: f64 = moves.outside.iter().map(|o| (-o).max(0.0)).sum();
    let carried = layout.step * moves.onward.iter().map(|o| o.abs()).sum::<f64>();
    let overtaking = Finished::new(road, task.terrain).overtaking();
    let length = road.plan.length();
    let c = &layout.profile.certificate;
    let all = json!({
        "site": { "title": site.title, "about": site.about, "epsg": site.epsg },
        "speed": task.design.speed,
        "icy": site.icy,
        "prices": {
            "cut": task.prices.cut, "fill": task.prices.fill, "borrow": task.prices.borrow, "waste": task.prices.waste,
            "haul": task.prices.haul, "yields": task.prices.yields, "paving": task.paving,
        },
        "from": [task.from.x, task.from.y],
        "to": [task.to.x, task.to.y],
        "curves": layout.curves.iter().map(|c| json!({
            "centre": [c.centre.x, c.centre.y], "radius": c.radius, "left": c.left, "spiral": c.spiral,
        })).collect::<Vec<_>>(),
        "grades": {
            "start": road.grades.start,
            "slopes": road.grades.slopes,
            "vertices": road.grades.vertices.iter().map(|v| [v.station, v.length]).collect::<Vec<_>>(),
        },
        "length": length,
        "cost": { "paving": task.paving * length, "earthworks": built.earthworks, "total": built.cost(task.paving) },
        "volumes": { "cut": cut, "fill": fill, "brought": brought, "taken": taken, "carried": carried },
        "overtaking": overtaking,
        // For each station: cut and fill in square metres, and the cubic metres that go on to the next one and come from outside
        "earth": {
            "step": layout.step,
            "cut": round(&areas.iter().map(|a| a.0).collect::<Vec<_>>(), 1),
            "fill": round(&areas.iter().map(|a| a.1).collect::<Vec<_>>(), 1),
            "onward": round(&moves.onward, 0),
            "outside": round(&moves.outside, 0),
        },
        // Together with the ground, these prices prove that no profile on this line costs less than the bound.
        "proof": {
            "bound": layout.profile.bound,
            "ideal": layout.profile.cost,
            "step": layout.step,
            "earth": c.earth, "rise": c.rise, "fall": c.fall, "crest": c.crest, "sag": c.sag, "lowest": c.lowest, "highest": c.highest,
            "pairs": layout.pairs.iter().zip(&c.pairs).map(|(p, price)| json!([p.a, p.b, p.part, p.limit, price.0, price.1])).collect::<Vec<_>>(),
        },
        "today": today.map(|t| json!({
            "step": t.step,
            "places": t.poses.iter().map(|p| round(&[p.at.x, p.at.y], 2)).collect::<Vec<_>>(),
            "heights": round(&t.profile.heights, 2),
            "length": t.length(), "sharpest": t.sharpest(),
            "earthworks": t.earthworks, "total": task.paving * t.length() + t.earthworks,
            "bound": t.profile.bound, "over": t.profile.over,
        })),
        "findings": built.findings.iter().map(|f| json!({
            "what": f.what, "clause": f.clause, "must": f.must, "kept": f.kept, "asked": f.asked, "found": f.found, "station": f.station,
        })).collect::<Vec<_>>(),
    });
    Report { cut, fill, brought, taken, carried, overtaking, all }
}
