//! Lays out a road over real terrain.

mod site;

use road::design::Design;
use road::layout::{Layout, Refiner, STRICT, Strictness, Task};
use road::plan::along;
use road::profile::Prices;
use road::search::{Search, fit};
use std::path::Path;
use std::time::Instant;

/// In dollars per cubic metre. docs/research.md says where they come from.
const PRICES: Prices = Prices { cut: 26.0, fill: 6.5, borrow: 26.0, waste: 10.5, haul: 0.004, yields: 0.92 };
const PAVING: f64 = 800.0;

fn show(what: &str, layout: &Layout) {
    println!(
        "{what}: {:.0} (+ {:.0} crowded, {:.0} squeezed, {:.0} for {:.2} m too much), {:.0} m, {} curves",
        layout.cost,
        layout.crowding,
        layout.squeezing,
        layout.profile.fine,
        layout.profile.over,
        layout.plan.length(),
        layout.curves.len()
    );
}

fn grades(task: &Task, layout: &Layout, which: usize) {
    let begun = Instant::now();
    let d = &task.design;
    let sections = road::corridor::sections(task.terrain, d, &layout.poses);
    let limits = vec![task.limits(); sections.len()];
    let problem = task.problem(layout.step, &sections, &limits);
    let rules = road::grades::Rules { grade: d.grade, crest: d.crest, sag: d.sag, shortest: d.shortest, worth: 5000.0 };
    match road::grades::build(&problem, rules, &layout.profile.heights, 1e9) {
        Some(g) => {
            println!(
                "{which} with {} parabolas: earthworks {:.0} instead of at least {:.0}, {:.0?}",
                g.vertices.len(),
                problem.cost(&g.heights(sections.len())),
                layout.profile.bound,
                begun.elapsed()
            );
            let road = road::check::Road { design: d.clone(), plan: layout.plan.clone(), grades: g };
            let finished = road::check::Finished::new(&road, task.terrain);
            let mut text = String::new();
            for f in finished.check() {
                let word = if f.kept {
                    "kept"
                } else if f.must {
                    "BROKEN"
                } else {
                    "not kept"
                };
                let at = f.station.map_or(String::new(), |s| format!(" at {s:.0} m"));
                text += &format!("{which}   {word}: {} ({}): {}, {}{at}\n", f.what, f.clause, f.asked, f.found);
            }
            println!("{text}{which}   overtaking on {:.0} %", 100.0 * finished.overtaking());
        }
        None => println!("{which}: nothing that can be built"),
    }
}

fn refine(task: &Task, curves: Vec<road::plan::Curve>, which: usize) -> Option<Layout> {
    let begun = Instant::now();
    let at = |part: f64| Strictness {
        fine: 150.0 * task.paving * (20.0 / part).sqrt(),
        squeeze: part * task.paving,
        crowd: 0.2 * task.paving / part.sqrt(),
    };
    let curves = fit(task, curves)?;
    let mut r = Refiner::new(task, &curves, 20.0, at(20.0)).ok()?;
    show(&format!("{which} start"), &r.best);
    for squeeze in [20.0, 2.0, 0.1] {
        r.stricter(at(squeeze));
        loop {
            let mut steps = 0;
            while steps < 80 && r.step() {
                steps += 1;
            }
            show(&format!("{which} {steps} steps, {:.0?}", begun.elapsed()), &r.best);
            if !r.simplify(6) {
                break;
            }
        }
    }
    let last = task.lay(&r.best.curves, 10.0, 1e-6, STRICT);
    if let Ok(layout) = &last {
        grades(task, layout, which);
    }
    match last {
        Ok(layout) => {
            show(&format!("{which} strictly"), &layout);
            Some(layout)
        }
        Err(e) => {
            println!("{which} strictly: {e:?}");
            None
        }
    }
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or("sites/rattlesnake.json".into());
    let count: usize = std::env::args().nth(2).map_or(3, |n| n.parse().unwrap());
    let (site, terrain) = site::Site::read(Path::new(&path)).unwrap();
    let real = site.road();
    let task = Task {
        terrain: &terrain,
        design: Design::new(site.speed, site.icy).unwrap(),
        prices: PRICES,
        paving: PAVING,
        from: real[0],
        to: real[real.len() - 1],
    };
    println!("{}, {} (EPSG {}): {:?}", site.title, site.about, site.epsg, task.design);
    let (poses, step) = along(&real, 10.0, task.design.watched());
    let length = step * (poses.len() - 1) as f64;
    let sharpest = 1.0 / poses.iter().map(|p| p.curvature.abs()).fold(0.0, f64::max);
    if let Some(p) = task.profile(&poses, step, 1e-5, 150.0 * PAVING) {
        println!(
            "the road of today: {:.0} for {length:.0} m, {:.0} of it for earth, {:.2} m too much, sharpest curve {sharpest:.0} m",
            PAVING * length + p.cost,
            p.cost,
            p.over
        );
    }
    let begun = Instant::now();
    let mut search = Search::new(&task);
    search.haste = 1.5;
    let mut lines = Vec::new();
    for _ in 0..count {
        let Some(curves) = search.run() else { break };
        println!("a line with {} curves, roughly {:.0}, after {:.0?}", curves.len(), search.found, begun.elapsed());
        lines.push(curves);
    }
    let task = &task;
    let mut layouts: Vec<Layout> = std::thread::scope(|s| {
        let all: Vec<_> = lines.into_iter().enumerate().map(|(i, curves)| s.spawn(move || refine(task, curves, i))).collect();
        all.into_iter().filter_map(|t| t.join().ok().flatten()).collect()
    });
    layouts.sort_by(|a, b| a.total().total_cmp(&b.total()));
    if let Some(best) = layouts.first() {
        show("best", best);
        for c in &best.curves {
            println!("  {:.0} {:.0} {} {:.0}", c.centre.x, c.centre.y, if c.left { "left" } else { "right" }, c.radius);
        }
    }
}
