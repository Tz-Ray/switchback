//! Lays out a road over real terrain.

mod output;

use job::{Built, News, Site, WAYS, find, finish, read_curves, refine, task};
use road::layout::Layout;
use road::plan::Curve;
use std::path::{Path, PathBuf};
use std::time::Instant;

const HELP: &str = "switchback SITE.json [options]

Lays out the cheapest road it can find between the ends of the road of today, and checks it against the design manual.

  --out FOLDER    where to write road.json and road.xml (LandXML); without it, nothing is written
  --searches N    how many different searches to begin with (4); each finds two lines
  --tries N       how many of the best of these lines are worked out (4)
  --speed MPH     the design speed (as the site says)
  --from FILE     go on with the road in a road.json from before, instead of looking for new lines
  --quiet         only the result";

struct Options {
    site: PathBuf,
    out: Option<PathBuf>,
    searches: usize,
    tries: usize,
    speed: Option<u32>,
    from: Option<PathBuf>,
    quiet: bool,
}

fn options() -> Result<Options, String> {
    let mut o = Options { site: PathBuf::new(), out: None, searches: 4, tries: 4, speed: None, from: None, quiet: false };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        let number = |text: String| text.parse::<u32>().map_err(|_| format!("{arg}: {text} is not a number"));
        match arg.as_str() {
            "--out" => o.out = Some(value()?.into()),
            "--searches" => o.searches = number(value()?)?.clamp(1, WAYS.len() as u32) as usize,
            "--tries" => o.tries = number(value()?)?.max(1) as usize,
            "--speed" => o.speed = Some(number(value()?)?),
            "--from" => o.from = Some(value()?.into()),
            "--quiet" => o.quiet = true,
            "--help" | "-h" => return Err(HELP.into()),
            other if other.starts_with('-') || !o.site.as_os_str().is_empty() => return Err(format!("what is {other}?\n\n{HELP}")),
            other => o.site = other.into(),
        }
    }
    if o.site.as_os_str().is_empty() { Err(HELP.into()) } else { Ok(o) }
}

struct Talk {
    quiet: bool,
    begun: Instant,
}

impl Talk {
    fn say(&self, which: usize, news: News) {
        let text = match news {
            _ if self.quiet => return,
            News::Better(_) => return,
            News::Found(layout, looked) => format!("found {} (it looked like {:.2})", describe(layout), looked / 1e6),
            News::Stricter(layout) => describe(layout),
            News::Finished(built) => {
                let broken: Vec<&str> = built.findings.iter().filter(|f| f.must && !f.kept).map(|f| f.what).collect();
                let over = built.above().map_or(String::new(), |a| format!(", whose earthworks are {:.1} % above the least", 100.0 * a));
                let parabolas = built.road.grades.vertices.len();
                let cost = built.cost(job::PAVING) / 1e6;
                format!("{cost:.2} million with {parabolas} parabolas{over}; broken: {broken:?}")
            }
            News::GivenUp(why) => format!("given up: {why}"),
        };
        eprintln!("{:6.0} s, {}: {text}", self.begun.elapsed().as_secs_f64(), which + 1);
    }
}

fn describe(l: &Layout) -> String {
    let over = if l.profile.over > 1e-3 { format!(", {:.1} m too steep or too close", l.profile.over) } else { String::new() };
    format!("{:.0} m, {} curves, {:.2} million{over}", l.plan.length(), l.curves.len(), l.cost / 1e6)
}

fn run() -> Result<(), String> {
    let o = options()?;
    let bytes = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let (site, terrain) = Site::read(&bytes(&o.site)?, &bytes(&o.site.with_extension("bin"))?).map_err(|e| format!("{}: {e}", o.site.display()))?;
    let (speed, today) = (o.speed.unwrap_or(site.speed), site.road());
    let task = task(&site, &terrain, today[0], today[today.len() - 1], speed)
        .ok_or(format!("there are no rules for {speed} mph, only for 25, 30, ... 60"))?;
    let talk = Talk { quiet: o.quiet, begun: Instant::now() };
    let earlier = o.from.as_ref().map(|p| read_curves(&bytes(p)?).map_err(|e| format!("{}: {e}", p.display()))).transpose()?;
    let searches = if earlier.is_some() { 0 } else { o.searches };
    let mut lines: Vec<(f64, Vec<Curve>)> = std::thread::scope(|s| {
        let (task, talk) = (&task, &talk);
        // The second time, each looks somewhere else.
        let all: Vec<_> = (0..searches).map(|i| s.spawn(move || find(task, i, 2, &|news| talk.say(i, news)))).collect();
        all.into_iter().filter_map(|t| t.join().ok()).flatten().collect()
    });
    lines.extend(earlier.map(|curves| (0.0, curves)));
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.truncate(o.tries);
    let mut results: Vec<Built> = std::thread::scope(|s| {
        let (task, talk) = (&task, &talk);
        let one = move |i: usize, curves: Vec<Curve>| finish(task, &refine(task, curves, &|news| talk.say(i, news))?, &|news| talk.say(i, news));
        let all: Vec<_> = lines.into_iter().enumerate().map(|(i, (_, curves))| s.spawn(move || one(i, curves))).collect();
        all.into_iter().filter_map(|t| t.join().ok().flatten()).collect()
    });
    results.sort_by(|a, b| a.broken().cmp(&b.broken()).then(a.cost(task.paving).total_cmp(&b.cost(task.paving))));
    let best = results.first().ok_or("found no road between these places for this speed")?;
    output::show(&site, &task, best, o.out.as_deref())
}

fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
