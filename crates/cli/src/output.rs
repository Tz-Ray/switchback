//! Says what came out, and writes it down.

use crate::site::Site;
use crate::{Built, areas, road_of_today};
use road::check::Finished;
use road::corridor::sections;
use road::landxml::{self, About};
use road::layout::Task;
use road::plan::Point;
use serde_json::{Value, json};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Date and time of day in UTC (the way to the date is Howard Hinnant's `civil_from_days`)
fn now() -> (String, String) {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (seconds / 86400 + 719_468, seconds % 86400);
    let era = days / 146_097;
    let day = days % 146_097;
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let of_month = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + u64::from(month <= 2);
    (format!("{year:04}-{month:02}-{of_month:02}"), format!("{:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60))
}

fn round(values: &[f64], digits: i32) -> Vec<f64> {
    let by = 10.0_f64.powi(digits);
    values.iter().map(|v| (v * by).round() / by).collect()
}

pub fn report(site: &Site, task: &Task, best: &Built, today: &[Point], out: Option<&Path>) -> Result<(), String> {
    let (road, layout) = (&best.road, &best.layout);
    let finished = Finished::new(road, task.terrain);
    let findings = finished.check();
    let sections = sections(task.terrain, &task.design, &layout.poses);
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
    let length = road.plan.length();
    let paving = task.paving * length;
    let total = paving + best.earthworks;

    println!("{}: {}", site.title, site.about);
    println!(
        "A road for {} mph, {length:.0} m long, with {} curves and {} parabolas",
        task.design.speed,
        layout.curves.len(),
        road.grades.vertices.len()
    );
    println!("  paving      {:6.2} million", paving / 1e6);
    println!(
        "  earthworks  {:6.2} million; on this line, no profile within the rules costs less than {:.2}",
        best.earthworks / 1e6,
        layout.profile.bound / 1e6
    );
    println!("  together    {:6.2} million", total / 1e6);
    println!(
        "  {cut:.0} m³ cut, {fill:.0} m³ filled, {brought:.0} m³ brought, {taken:.0} m³ taken away; carried {:.0} m on average",
        carried / fill.max(1.0)
    );
    println!("  one could overtake on {:.0} % of it", 100.0 * finished.overtaking());
    let old = road_of_today(task, today);
    if let Some((poses, step, profile)) = &old {
        let length = step * (poses.len() - 1) as f64;
        let sharpest = 1.0 / poses.iter().map(|p| p.curvature.abs()).fold(0.0, f64::max);
        println!("The line of today's road, built anew with the same prices: {:.2} million", (task.paving * length + profile.cost) / 1e6);
        println!("  {length:.0} m long, its sharpest curve has about {:.0} m; {:.0} m are asked for", sharpest, task.design.radius);
    }
    println!();
    for f in &findings {
        let word = if f.kept {
            "kept    "
        } else if f.must {
            "BROKEN  "
        } else {
            "not kept"
        };
        let at = f.station.map_or(String::new(), |s| format!(", at {s:.0} m"));
        println!("  {word}  {} ({}): {}; {}{at}", f.what, f.clause, f.asked, f.found);
    }

    let Some(folder) = out else { return Ok(()) };
    let c = &layout.profile.certificate;
    let today: Option<Value> = old.map(|(poses, step, p)| {
        json!({
            "step": step,
            "places": poses.iter().map(|p| round(&[p.at.x, p.at.y], 2)).collect::<Vec<_>>(),
            "heights": round(&p.heights, 2),
            "earthworks": p.cost, "bound": p.bound, "over": p.over,
        })
    });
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
        "cost": { "paving": paving, "earthworks": best.earthworks, "total": total },
        "volumes": { "cut": cut, "fill": fill, "brought": brought, "taken": taken, "carried": carried },
        // Together with the ground, these prices prove that no profile on this line costs less than the bound.
        "proof": {
            "bound": layout.profile.bound,
            "ideal": layout.profile.cost,
            "step": layout.step,
            "earth": c.earth, "rise": c.rise, "fall": c.fall, "crest": c.crest, "sag": c.sag, "lowest": c.lowest, "highest": c.highest,
            "pairs": layout.pairs.iter().zip(&c.pairs).map(|(p, price)| json!([p.a, p.b, p.part, p.limit, price.0, price.1])).collect::<Vec<_>>(),
        },
        "today": today,
        "findings": findings.iter().map(|f| json!({
            "what": f.what, "clause": f.clause, "must": f.must, "kept": f.kept, "asked": f.asked, "found": f.found, "station": f.station,
        })).collect::<Vec<_>>(),
    });
    let (date, time) = now();
    let xml = landxml::write(&finished, &About { name: &site.title, epsg: site.epsg, date: &date, time: &time });
    let text = serde_json::to_string(&all).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for (name, text) in [("road.json", text), ("road.xml", xml)] {
        let path = folder.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    println!("\nWritten to {}: road.xml for programs that read LandXML, and road.json with the proof", folder.display());
    Ok(())
}
