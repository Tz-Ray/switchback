//! The roads in results/ are built again from their curves and grades. What the files and the README say about them has to be what comes out.

use job::{Site, Today, areas, read_curves, task};
use road::check::{Finished, Road, SPACING};
use road::corridor::sections;
use road::grades::{Grades, Vertex};
use serde_json::Value;

fn read(path: &str) -> Vec<u8> {
    let path = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn text(path: &str) -> String {
    String::from_utf8(read(path)).unwrap()
}

/// What the README has in a row of its table: first the new road at Rattlesnake Grade and today's line, then the same for Spirit Lake
fn row(readme: &str, name: &str) -> [String; 4] {
    let line = readme.lines().find(|l| l.starts_with(&format!("| {name} |"))).unwrap_or_else(|| panic!("the README has no row {name}"));
    let cells: Vec<&str> = line.split('|').skip(2).map(str::trim).collect();
    [0, 1, 2, 3].map(|i| cells[i].to_string())
}

/// Builds a road again and compares. It is the first or the second in the table of the README.
fn check(place: usize, name: &str) {
    let readme = text("README.md");
    let (site, terrain) = Site::read(&read(&format!("sites/{name}.json")), &read(&format!("sites/{name}.bin"))).unwrap();
    let file = read(&format!("results/{name}/road.json"));
    let said: Value = serde_json::from_slice(&file).unwrap();
    let number = |v: &Value| v.as_f64().unwrap();
    let list = |v: &Value| v.as_array().unwrap().clone();
    let line = site.road();
    let task = task(&site, &terrain, line[0], line[line.len() - 1], site.speed).unwrap();
    let layout = task.lay(&read_curves(&file).unwrap(), SPACING, 1e-6, f64::INFINITY).unwrap();
    let grades = Grades {
        start: number(&said["grades"]["start"]),
        length: layout.plan.length(),
        slopes: list(&said["grades"]["slopes"]).iter().map(number).collect(),
        vertices: list(&said["grades"]["vertices"]).iter().map(|v| Vertex { station: number(&v[0]), length: number(&v[1]) }).collect(),
    };
    let sections = sections(&terrain, &task.design, &layout.poses, task.ends);
    let limits = task.limits(&layout.poses, &sections);
    let dug = areas(&task, &layout.poses, &grades.heights(sections.len()));
    let earthworks = task.problem(layout.step, &sections, &limits, &layout.pairs).cost_of(&dug);
    let road = Road { design: task.design.clone(), plan: layout.plan.clone(), grades };
    let findings = Finished::new(&road, &terrain).check();
    let bound = task.proven(&layout).bound;
    println!("{name}: {:.3} m, earthworks {earthworks:.0}, at least {bound:.0}", road.plan.length());

    // road.json, and what of it the page gets
    let near = |a: f64, b: f64, off: f64| assert!((a / b - 1.0).abs() < off, "{name}: {a} is not {b}");
    near(earthworks, number(&said["cost"]["earthworks"]), 1e-6);
    near(bound, number(&said["proof"]["bound"]), 1e-4);
    assert!(bound <= earthworks);
    let page: Value = serde_json::from_slice(&read(&format!("results/{name}/page.json"))).unwrap();
    for part in ["cost", "findings", "length", "curves", "grades"] {
        assert_eq!(page[0]["report"][part], said[part], "{name}: {part} on the page");
    }
    near(number(&page[0]["report"]["proof"]["bound"]), bound, 1e-4);
    near(1.0 + number(&page[0]["report"]["proof"]["above"]), earthworks / bound, 1e-4);

    // The list of rules, there and in result.txt
    let result = text(&format!("results/{name}/result.txt"));
    assert_eq!(findings.len(), list(&said["findings"]).len());
    for (f, s) in findings.iter().zip(list(&said["findings"])) {
        assert_eq!(
            (f.what, f.clause, f.must, f.kept),
            (s["what"].as_str().unwrap(), s["clause"].as_str().unwrap(), s["must"] == true, s["kept"] == true)
        );
        assert_eq!([&f.asked, &f.found], [s["asked"].as_str().unwrap(), s["found"].as_str().unwrap()], "{name}: {}", f.what);
        let line = format!("  {}  {} ({}): {}; {}", if f.kept { "kept    " } else { "not kept" }, f.what, f.clause, f.asked, f.found);
        assert!(result.contains(&line), "{name}/result.txt lacks {line}");
    }
    assert!(result.contains(&format!("costs less than {:.2}\n", bound / 1e6)), "{name}/result.txt has another bound");

    // The README
    let here = |name: &str| row(&readme, name)[2 * place].clone();
    let million = |x: f64| format!("{:.2} million $", x / 1e6);
    assert_eq!(here("Earthworks alone"), million(earthworks));
    assert_eq!(here("Earthworks and paving"), million(earthworks + task.paving * road.plan.length()));
    assert_eq!(here("No heights on this line can do it for less than"), million(bound));
    assert_eq!(here("So it is at most so much above the least"), format!("{:.1} %", 100.0 * (earthworks / bound - 1.0)));
    let of = |must: bool| {
        let all: Vec<bool> = findings.iter().filter(|f| f.must == must).map(|f| f.kept).collect();
        (all.iter().filter(|k| **k).count(), all.len())
    };
    assert_eq!(here("Rules that must hold"), format!("{} of {} kept", of(true).0, of(true).1));
    assert_eq!(of(false), (0, 3), "the README speaks of three pieces of advice");
    assert!(readme.contains("**Three pieces of advice in the manuals are not followed:**"));
    let today = Today::new(&task, &line).unwrap();
    let sharper = today.sharper(task.design.radius);
    println!("  today: {sharper} curves are too sharp, the sharpest has {:.0} m", today.sharpest());
    assert_eq!(said["today"]["sharper"].as_u64(), Some(sharper as u64));
    assert_eq!(row(&readme, "Sharpest curve")[2 * place + 1], format!("about {:.0} m", today.sharpest()));
    if name == "spirit" {
        assert!(sharper == 3 && readme.contains("about three of theirs"), "{sharper}");
    }
}

#[test]
fn rattlesnake_grade_is_what_is_said_about_it() {
    check(0, "rattlesnake");
}

#[test]
fn spirit_lake_highway_is_what_is_said_about_it() {
    check(1, "spirit");
}
