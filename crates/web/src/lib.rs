//! Lays out roads for a web page. The page puts questions into memory as JSON and calls the functions at the end of this file. They take a
//! while, so each runs in a worker of its own, and tells the page about every step while it goes on.

use job::page::{message, today};
use job::{News, Site, Today, find, finish, refine, task};
use road::plan::{Curve, point};
use road::terrain::Terrain;
use serde::Deserialize;
use serde_json::Value;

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
    /// Or which line to go on with: centre, radius, 1 for a curve to the left, and the length of the spirals. A straight line has none. Whoever
    /// does not say anything here asks about the road that is there today.
    curves: Option<Vec<[f64; 5]>>,
    #[serde(default)]
    date: String,
}

/// Answers a question and tells everything on the way.
pub fn answer(site: &Site, terrain: &Terrain, question: &[u8], tell: &dyn Fn(&Value)) -> Result<(), String> {
    let ask: Ask = serde_json::from_slice(question).map_err(|e| e.to_string())?;
    let (from, to) = (point(ask.from[0], ask.from[1]), point(ask.to[0], ask.to[1]));
    if !terrain.contains(from) || !terrain.contains(to) {
        return Err("both ends have to be on the map".into());
    }
    let task = task(site, terrain, from, to, ask.speed).ok_or("there are no rules for this speed")?;
    let news = |news: News| tell(&message(site, &task, &ask.date, &news));
    if ask.lines > 0 {
        find(&task, ask.way, ask.lines, &news);
    } else if let Some(curves) = &ask.curves {
        let curve = |c: &[f64; 5]| Curve { centre: point(c[0], c[1]), radius: c[2], left: c[3] > 0.5, spiral: c[4] };
        match refine(&task, curves.iter().map(curve).collect(), &news) {
            Some(curves) => _ = finish(&task, &curves, &news),
            None => news(News::GivenUp("the curves do not fit together")),
        }
    } else if let Some(t) = Today::new(&task, &site.road()) {
        tell(&today(&task, &t));
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
mod page {
    use super::*;
    use serde_json::json;
    use std::sync::OnceLock;

    static MAP: OnceLock<(Site, Terrain)> = OnceLock::new();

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
    use serde_json::json;
    use std::cell::RefCell;

    /// 1,000 by 1,000 metres, 20 metres apart, in steps of 2 centimetres
    fn site(height: impl Fn(f64, f64) -> f64) -> (Site, Terrain) {
        let (columns, rows) = (51, 51);
        let heights: Vec<u8> = (0..rows * columns)
            .flat_map(|i| ((height(20.0 * (i % columns) as f64, 20.0 * (i / columns) as f64) / 0.02) as u16).to_le_bytes())
            .collect();
        let about = json!({
            "title": "Hill", "about": "", "epsg": 26911, "speed": 25, "icy": false, "corner": [5000.0, 7000.0], "cell": 20.0,
            "columns": columns, "rows": rows, "lowest": 0.0, "unit": 0.02, "road": [[5100.0, 7100.0], [5500.0, 7300.0], [5900.0, 7900.0]],
        });
        Site::read(about.to_string().as_bytes(), &heights).unwrap()
    }

    #[test]
    fn a_straight_line_is_finished_like_any_other() {
        // Even, with half a step more, so that nothing is rounded the wrong way
        let (site, terrain) = site(|x, _| 20.01 + 0.02 * x);
        let told = RefCell::new(Vec::new());
        let ask = |more: Value| {
            let mut question = json!({ "from": [5300.0, 7500.0], "to": [5700.0, 7500.0], "speed": 25, "date": "2026-12-31" });
            question.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            answer(&site, &terrain, question.to_string().as_bytes(), &|v| told.borrow_mut().push(v.clone())).unwrap();
            told.take()
        };
        let all = ask(json!({ "curves": [] }));
        let last = &all[all.len() - 1];
        assert!(last["what"] == "finished" && last["broken"] == 0 && last["report"]["length"] == 400.0, "{}", last["what"]);
        // Nothing has to be dug, so there is no share of it to be saved.
        assert_eq!(last["report"]["proof"]["above"], Value::Null);
        assert_eq!(ask(json!({}))[0]["what"], "today");
    }

    #[test]
    fn a_road_over_a_small_hill() {
        let (site, terrain) = site(|x, y| 20.0 + 14.0 * (x * 0.006).sin() * (y * 0.005).cos() + 0.03 * y);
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
