//! Says what came out, and writes it down.

use job::{Built, Site, Today, page, report};
use road::check::Finished;
use road::landxml::{self, About};
use road::layout::Task;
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

pub fn show(site: &Site, task: &Task, best: &Built, out: Option<&Path>) -> Result<(), String> {
    let today = Today::new(task, &site.road());
    let report = report(site, task, best, today.as_ref());
    let (road, layout) = (&best.road, &best.layout);
    let length = road.plan.length();
    println!("{}: {}", site.title, site.about);
    println!(
        "A road for {} mph, {length:.0} m long, with {} curves and {} parabolas",
        task.design.speed,
        layout.curves.len(),
        road.grades.vertices.len()
    );
    println!("  paving      {:6.2} million", task.paving * length / 1e6);
    let proven = if best.broken() == 0 {
        format!("on this line, no profile within the rules costs less than {:.2}", best.proof.bound / 1e6)
    } else {
        "no profile that keeps all rules was found on this line".into()
    };
    println!("  earthworks  {:6.2} million; {proven}", best.earthworks / 1e6);
    println!("  together    {:6.2} million", best.cost(task.paving) / 1e6);
    println!(
        "  {:.0} m³ cut, {:.0} m³ filled, {:.0} m³ brought, {:.0} m³ taken away; carried {:.0} m on average",
        report.cut,
        report.fill,
        report.brought,
        report.taken,
        report.carried / report.fill.max(1.0)
    );
    println!("  one could overtake on {:.0} % of it", 100.0 * report.overtaking);
    if let Some(t) = &today {
        println!("The line of today's road, built anew with the same prices: {:.2} million", (task.paving * t.length() + t.earthworks) / 1e6);
        let (radius, count) = (task.design.radius, t.sharper(task.design.radius));
        println!(
            "  {:.0} m long; about {count} of its curves are sharper than the {radius:.0} m that are asked for, the sharpest has about {:.0} m",
            t.length(),
            t.sharpest()
        );
        if t.profile.over > 0.01 {
            println!("  and even so its profile breaks rules by {:.1} m in all", t.profile.over);
        }
    }
    println!();
    for f in &best.findings {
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
    let (date, time) = now();
    let xml = landxml::write(&Finished::new(road, task.terrain), &About { name: &site.title, epsg: site.epsg, date: &date, time: &time });
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let road = page::finished(site, task, &date, best).to_string();
    let line = today.as_ref().map_or("null".into(), |t| page::today(task, t).to_string());
    let page = format!("[{road},{line}]");
    for (name, text) in [("road.json", report.all.to_string()), ("road.xml", xml), ("page.json", page)] {
        let path = folder.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    println!("\nWritten to {}: road.xml for programs that read LandXML, road.json with the proof, and page.json for the web page", folder.display());
    Ok(())
}
