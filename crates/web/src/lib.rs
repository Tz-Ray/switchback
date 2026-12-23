//! Lays out roads for a web page. The page puts questions into memory as JSON and calls the functions at the end of this file. They take a
//! while, so each runs in a worker of its own, and tells the page about every step while it goes on.

use job::{Built, News, Site, Today, find, finish, refine, report, task};
use road::check::Finished;
use road::landxml::{self, About};
use road::layout::{Layout, Task};
use road::plan::{Curve, point};
use road::terrain::Terrain;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Ask {
    from: [f64; 2],
    to: [f64; 2],
    speed: u32,
    /// How to search, and how many lines to find
    #[serde(default)]
    way: usize,
    #[serde(default)]
    lines: usize,
    /// Or which line to go on with: centre, radius, 1 for a curve to the left, and the length of the spirals
    #[serde(default)]
    curves: Vec<[f64; 5]>,
    #[serde(default)]
    date: String,
}

fn curves(l: &Layout) -> Vec<[f64; 5]> {
    l.curves.iter().map(|c| [c.centre.x, c.centre.y, c.radius, if c.left { 1.0 } else { 0.0 }, c.spiral]).collect()
}

fn tenth(x: f64) -> f64 {
    (10.0 * x).round() / 10.0
}

fn line(l: &Layout) -> Value {
    let places: Vec<f64> = l.poses.iter().zip(&l.profile.heights).flat_map(|(p, z)| [tenth(p.at.x), tenth(p.at.y), tenth(*z)]).collect();
    json!({ "line": places, "length": l.plan.length(), "cost": l.cost, "total": l.total(), "over": l.profile.over, "count": l.curves.len() })
}

fn with(mut value: Value, what: &str, more: impl Into<Value>) -> Value {
    value[what] = more.into();
    value
}

/// What the page is told, if anything
fn message(site: &Site, task: &Task, date: &str, news: &News) -> Option<Value> {
    Some(match news {
        News::Found(l, looked) => with(with(with(line(l), "curves", curves(l)), "looked", *looked), "what", "found"),
        News::Better(l) => with(line(l), "what", "better"),
        News::Stricter(l) => with(line(l), "what", "stricter"),
        News::Finished(built) => finished(site, task, date, built),
        News::GivenUp(why) => json!({ "what": "given up", "why": why }),
    })
}

fn finished(site: &Site, task: &Task, date: &str, built: &Built) -> Value {
    let f = Finished::new(&built.road, task.terrain);
    // For each station: five places across the road, from the left to the right
    let across = (0..f.poses.len()).flat_map(|i| f.across(i)).flat_map(|(p, z)| [p.x, p.y, z].map(|v| (100.0 * v).round() / 100.0));
    let banks = f.poses.iter().map(|p| [p.angle, p.curvature, built.road.design.banked(p.curvature)]);
    let xml = landxml::write(&f, &About { name: &site.title, epsg: site.epsg, date, time: "00:00:00" });
    json!({
        "what": "finished",
        "broken": built.broken(),
        "report": report(site, task, built, None).all,
        "across": across.collect::<Vec<f64>>(),
        "banks": banks.collect::<Vec<_>>(),
        "heights": f.heights,
        "step": f.step,
        "ground": f.poses.iter().map(|p| tenth(task.terrain.height(p.at))).collect::<Vec<_>>(),
        "xml": xml,
    })
}

/// Answers a question and tells everything on the way.
pub fn answer(site: &Site, terrain: &Terrain, question: &[u8], tell: &dyn Fn(&Value)) -> Result<(), String> {
    let ask: Ask = serde_json::from_slice(question).map_err(|e| e.to_string())?;
    let (from, to) = (point(ask.from[0], ask.from[1]), point(ask.to[0], ask.to[1]));
    if !terrain.contains(from) || !terrain.contains(to) {
        return Err("both ends have to be on the map".into());
    }
    let task = task(site, terrain, from, to, ask.speed).ok_or("there are no rules for this speed")?;
    let news = |news: News| {
        if let Some(message) = message(site, &task, &ask.date, &news) {
            tell(&message);
        }
    };
    if ask.lines > 0 {
        find(&task, ask.way, ask.lines, &news);
    } else if !ask.curves.is_empty() {
        let curve = |c: &[f64; 5]| Curve { centre: point(c[0], c[1]), radius: c[2], left: c[3] > 0.5, spiral: c[4] };
        match refine(&task, ask.curves.iter().map(curve).collect(), &news) {
            Some(curves) => _ = finish(&task, &curves, &news),
            None => news(News::GivenUp("the curves do not fit together")),
        }
    } else if let Some(t) = Today::new(&task, &site.road()) {
        let total = task.paving * t.length() + t.earthworks;
        let heights: Vec<f64> = t.profile.heights.iter().map(|z| tenth(*z)).collect();
        let line: Vec<f64> = t.poses.iter().zip(&heights).flat_map(|(p, z)| [tenth(p.at.x), tenth(p.at.y), *z]).collect();
        tell(&json!({ "what": "today", "total": total, "length": t.length(), "sharpest": t.sharpest(), "over": t.profile.over, "line": line }));
    }
    Ok(())
}

static MAP: OnceLock<(Site, Terrain)> = OnceLock::new();

#[cfg(target_arch = "wasm32")]
mod page {
    use super::*;

    #[link(wasm_import_module = "page")]
    unsafe extern "C" {
        /// Takes a message in JSON.
        safe fn tell(text: *const u8, length: usize);
    }

    fn say(value: &Value) {
        let text = value.to_string();
        tell(text.as_ptr(), text.len());
    }

    /// Memory for the page to write to. Whoever gets it takes it back.
    #[unsafe(no_mangle)]
    extern "C" fn room(length: usize) -> *mut u8 {
        Box::leak(vec![0_u8; length].into_boxed_slice()).as_mut_ptr()
    }

    /// # Safety
    /// `at` has to come from `room` with the same length, and may be used only once.
    unsafe fn taken(at: *mut u8, length: usize) -> Box<[u8]> {
        // SAFETY: see above
        unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, length)) }
    }

    /// Takes the map: its description and its heights.
    ///
    /// # Safety
    /// As for `taken`
    #[unsafe(no_mangle)]
    unsafe extern "C" fn map(about: *mut u8, about_length: usize, heights: *mut u8, heights_length: usize) {
        // SAFETY: the page promises it.
        let (about, heights) = unsafe { (taken(about, about_length), taken(heights, heights_length)) };
        match Site::read(&about, &heights) {
            Ok(map) => _ = MAP.set(map),
            Err(why) => say(&json!({ "what": "error", "why": why })),
        }
    }

    /// Answers a question.
    ///
    /// # Safety
    /// As for `taken`
    #[unsafe(no_mangle)]
    unsafe extern "C" fn ask(question: *mut u8, length: usize) {
        // SAFETY: the page promises it.
        let question = unsafe { taken(question, length) };
        let Some((site, terrain)) = MAP.get() else {
            return say(&json!({ "what": "error", "why": "there is no map yet" }));
        };
        if let Err(why) = answer(site, terrain, &question, &say) {
            say(&json!({ "what": "error", "why": why }));
        }
        say(&json!({ "what": "done" }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_road_over_a_small_hill() {
        // 1,000 by 1,000 metres, 20 metres apart, in steps of 2 centimetres
        let (columns, rows) = (51, 51);
        let height = |x: f64, y: f64| 20.0 + 14.0 * (x * 0.006).sin() * (y * 0.005).cos() + 0.03 * y;
        let heights: Vec<u8> = (0..rows * columns)
            .flat_map(|i| ((height(20.0 * (i % columns) as f64, 20.0 * (i / columns) as f64) / 0.02) as u16).to_le_bytes())
            .collect();
        let about = json!({
            "title": "Hill", "about": "", "epsg": 26911, "speed": 25, "icy": false, "corner": [5000.0, 7000.0], "cell": 20.0,
            "columns": columns, "rows": rows, "lowest": 0.0, "unit": 0.02, "road": [[5100.0, 7100.0], [5500.0, 7300.0], [5900.0, 7900.0]],
        });
        let (site, terrain) = Site::read(about.to_string().as_bytes(), &heights).unwrap();
        let told = RefCell::new(Vec::new());
        let ask = |question: Value| {
            answer(&site, &terrain, question.to_string().as_bytes(), &|v| told.borrow_mut().push(v.clone())).unwrap();
            told.take()
        };
        let found = ask(json!({ "from": [5100.0, 7100.0], "to": [5900.0, 7900.0], "speed": 25, "way": 0, "lines": 1 }));
        assert_eq!(found[0]["what"], "found");
        let curves = &found[0]["curves"];
        let all = ask(json!({ "from": [5100.0, 7100.0], "to": [5900.0, 7900.0], "speed": 25, "curves": curves, "date": "2026-12-31" }));
        let last = &all[all.len() - 1];
        assert_eq!(last["what"], "finished");
        assert_eq!(last["across"].as_array().unwrap().len(), 15 * last["heights"].as_array().unwrap().len());
        assert!(last["xml"].as_str().unwrap().contains("LandXML-1.2") && last["report"]["cost"]["total"].as_f64().unwrap() > 8e5);
        // It never gets dearer while the rules stay the same.
        let totals: Vec<(bool, f64)> = all[..all.len() - 1].iter().map(|v| (v["what"] == "better", v["total"].as_f64().unwrap())).collect();
        assert!(totals.windows(2).all(|w| !w[1].0 || w[1].1 <= w[0].1 + 1e-6), "{totals:?}");
        let today = ask(json!({ "from": [5100.0, 7100.0], "to": [5900.0, 7900.0], "speed": 25 }));
        assert!(today[0]["what"] == "today" && today[0]["length"].as_f64().unwrap() > 1000.0);
        let wrong = br#"{"from":[0,0],"to":[1,1],"speed":25}"#;
        assert!(answer(&site, &terrain, wrong, &|_| ()).is_err());
    }
}
