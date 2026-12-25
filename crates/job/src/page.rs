//! What the web page is told, as data.

use crate::{Built, News, Site, Today, report};
use road::check::Finished;
use road::landxml::{self, About};
use road::layout::{Layout, Task};
use serde_json::{Value, json};

fn tenth(x: f64) -> f64 {
    (10.0 * x).round() / 10.0
}

fn line(what: &str, l: &Layout) -> Value {
    let places: Vec<f64> = l.poses.iter().zip(&l.profile.heights).flat_map(|(p, z)| [p.at.x, p.at.y, *z].map(tenth)).collect();
    json!({
        "what": what, "line": places, "length": l.plan.length(), "cost": l.cost, "total": l.total(), "over": l.profile.over,
        "count": l.curves.len(),
    })
}

/// The line of the road that is there
pub fn today(task: &Task, t: &Today) -> Value {
    let places: Vec<f64> = t.poses.iter().zip(&t.profile.heights).flat_map(|(p, z)| [p.at.x, p.at.y, *z].map(tenth)).collect();
    json!({
        "what": "today", "total": task.paving * t.length() + t.earthworks, "length": t.length(), "sharpest": t.sharpest(),
        "over": t.profile.over, "line": places,
    })
}

/// A finished road, with everything that is needed to draw it and to drive on it
pub fn finished(site: &Site, task: &Task, date: &str, built: &Built) -> Value {
    let f = Finished::new(&built.road, task.terrain);
    // For each station: five places across the road, from the left to the right
    let across = (0..f.poses.len()).flat_map(|i| f.across(i)).flat_map(|(p, z)| [p.x, p.y, z].map(|v| (100.0 * v).round() / 100.0));
    let banks = f.poses.iter().map(|p| [p.angle, p.curvature, built.road.design.banked(p.curvature)].map(|v| (1e6 * v).round() / 1e6));
    let mut all = report(site, task, built, None).all;
    // The page does not check the proof, and it is long.
    all["proof"] = json!({ "bound": built.proof.bound, "above": built.above() });
    json!({
        "what": "finished",
        "broken": built.broken(),
        "report": all,
        "across": across.collect::<Vec<f64>>(),
        "banks": banks.collect::<Vec<_>>(),
        "heights": f.heights.iter().map(|z| (1000.0 * z).round() / 1000.0).collect::<Vec<_>>(),
        "step": f.step,
        "ground": f.poses.iter().map(|p| tenth(task.terrain.height(p.at))).collect::<Vec<_>>(),
        "xml": landxml::write(&f, &About { name: &site.title, epsg: site.epsg, date, time: "00:00:00" }),
    })
}

pub fn message(site: &Site, task: &Task, date: &str, news: &News) -> Value {
    match news {
        News::Found(l, looked) => {
            let mut value = line("found", l);
            // Centre, radius, 1 for a curve to the left, and the length of the spirals
            let curve = |c: &road::plan::Curve| [c.centre.x, c.centre.y, c.radius, if c.left { 1.0 } else { 0.0 }, c.spiral];
            value["curves"] = l.curves.iter().map(curve).collect::<Vec<_>>().into();
            value["looked"] = (*looked).into();
            value
        }
        News::Better(l) => line("better", l),
        News::Stricter(l) => line("stricter", l),
        News::Finished(built) => finished(site, task, date, built),
        News::GivenUp(why) => json!({ "what": "given up", "why": why }),
    }
}
