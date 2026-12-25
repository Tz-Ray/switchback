//! Checks a finished road against the design manual, from its shape alone: nothing here knows how the road was found.

use crate::corridor::{Cross, REACH, Side, cross};
use crate::design::{Design, FOOT, method_5, of_speed};
use crate::grades::Grades;
use crate::plan::{Plan, Point, Pose};
use crate::terrain::Terrain;

/// A road that is finished: its line and its profile
#[derive(Clone, Debug)]
pub struct Road {
    pub design: Design,
    pub plan: Plan,
    pub grades: Grades,
}

/// What came out for one rule
#[derive(Clone, Debug)]
pub struct Finding {
    pub what: &'static str,
    /// Where the rule is written. WSDOT: Design Manual M 22-01.24 of the Washington State Department of Transportation
    pub clause: &'static str,
    /// The others are advice: a road may do without, for a reason.
    pub must: bool,
    pub kept: bool,
    pub asked: String,
    pub found: String,
    /// Where it is worst, in metres from the start
    pub station: Option<f64>,
}

/// How high above the road a driver's eyes are, the lowest thing they must see to stop, and another car, in metres
const EYE: f64 = 3.5 * FOOT;
const THING: f64 = 2.0 * FOOT;

/// Stations are looked at so far apart, or a little less.
pub const SPACING: f64 = 5.0;

/// The road with its slopes, as it lies in the ground
pub struct Finished<'a> {
    pub road: &'a Road,
    pub terrain: &'a Terrain,
    pub step: f64,
    pub poses: Vec<Pose>,
    pub heights: Vec<f64>,
    pub crosses: Vec<Cross>,
}

impl<'a> Finished<'a> {
    pub fn new(road: &'a Road, terrain: &'a Terrain) -> Finished<'a> {
        let count = (road.plan.length() / SPACING).ceil() as usize + 1;
        let step = road.plan.length() / (count - 1) as f64;
        let poses: Vec<Pose> = (0..count).map(|i| road.plan.watched(i as f64 * step, road.design.watched())).collect();
        let heights = road.grades.heights(count);
        let crosses = poses.iter().zip(&heights).map(|(p, z)| cross(terrain, &road.design, p, *z)).collect();
        Finished { road, terrain, step, poses, heights, crosses }
    }

    /// Where the road is at a station, from the left to the right: where the slope meets the ground, the edge, the middle, the other edge and
    /// the other slope
    pub fn across(&self, i: usize) -> [(Point, f64); 5] {
        let (pose, z) = (&self.poses[i], self.heights[i]);
        let left = Point::direction(pose.angle).left();
        let [a, b] = Side::both(&self.road.design, pose);
        let reach = self.crosses[i].reach;
        let toe = |side: usize, sign: f64| {
            let p = pose.at + left * (sign * reach[side].max([a.edge, b.edge][side] + 0.01));
            (p, self.terrain.height(p))
        };
        [toe(0, 1.0), (pose.at + left * a.edge, z + a.rise), (pose.at, z), (pose.at + left * -b.edge, z + b.rise), toe(1, -1.0)]
    }

    /// How high the finished ground is at a place that lies beside the stations `from` to `to`
    fn ground(&self, p: Point, from: usize, to: usize) -> f64 {
        let near = |i: &usize| (self.poses[*i].at - p).dot(self.poses[*i].at - p);
        let i = (from..=to).min_by(|a, b| near(a).total_cmp(&near(b))).expect("there are stations");
        let pose = &self.poses[i];
        let way = p - pose.at;
        let along = way.dot(Point::direction(pose.angle));
        let left = way.dot(Point::direction(pose.angle).left());
        let side = Side::both(&self.road.design, pose)[usize::from(left < 0.0)];
        let (lowest, highest) = side.allowed(&self.road.design, left.abs());
        let z = self.heights[i] + along * self.road.grades.slope(i as f64 * self.step);
        self.terrain.height(p).clamp(z + lowest, z + highest)
    }

    /// How far a driver at a station sees something of a height on the same lane, measured along the middle of that lane and looking no further
    /// than `most`. `forward`: driving towards the end of the road, on the right side of it
    pub fn sees(&self, from: usize, forward: bool, height: f64, most: f64) -> f64 {
        let lane = if forward { -0.5 } else { 0.5 } * self.road.design.shape.lane;
        let place = |i: usize| {
            let pose = &self.poses[i];
            let bank = Side::both(&self.road.design, pose)[usize::from(lane < 0.0)];
            (pose.at + Point::direction(pose.angle).left() * lane, self.heights[i] + bank.rise * lane.abs() / bank.edge)
        };
        let (eye, z) = place(from);
        let z = z + EYE;
        // Whether something so many stations ahead is hidden, for the one before it `part` = 0
        let hidden = |n: usize, part: f64| {
            let (there, before) = if forward { (from + n, from + n - 1) } else { (from - n, from - n + 1) };
            let ((a, low), (b, high)) = (place(before), place(there));
            let (thing, top) = (a + (b - a) * part, low + (high - low) * part + height);
            let samples = 2 * n;
            (1..samples).any(|k| {
                let part = k as f64 / samples as f64;
                self.ground(eye + (thing - eye) * part, from.min(there), from.max(there)) > z + (top - z) * part + 1e-3
            })
        };
        let left = if forward { self.poses.len() - 1 - from } else { from };
        let mut way = 0.0;
        for n in 1..=left {
            let [before, there] = [n - 1, n].map(|n| place(if forward { from + n } else { from - n }).0);
            let piece = (there - before).length();
            if hidden(n, 1.0) {
                let (mut seen, mut unseen) = (0.0, 1.0);
                for _ in 0..7 {
                    let middle = 0.5 * (seen + unseen);
                    *(if hidden(n, middle) { &mut unseen } else { &mut seen }) = middle;
                }
                return (way + seen * piece).min(most);
            }
            way += piece;
            if way >= most {
                break;
            }
        }
        most // or the end of the road
    }

    /// The least of a value over all stations, and where
    fn least(&self, value: impl Fn(usize) -> f64) -> (f64, f64) {
        let all = (0..self.poses.len()).map(|i| (value(i), i as f64 * self.step));
        all.min_by(|a, b| a.0.total_cmp(&b.0)).expect("there are stations")
    }

    /// By how much slopes of different parts of the road overlap at the worst place, and where. Not above 0: not at all
    fn overlap(&self) -> (f64, f64) {
        let mut worst = (f64::NEG_INFINITY, 0.0);
        let widest = self.crosses.iter().flat_map(|c| c.reach).fold(0.0, f64::max);
        for (i, a) in self.poses.iter().enumerate() {
            for (side, sign) in [(0, 1.0), (1, -1.0)] {
                let toe = a.at + Point::direction(a.angle).left() * (sign * self.crosses[i].reach[side]);
                let mut j = 0;
                while j < self.poses.len() {
                    let b = &self.poses[j];
                    let away = (b.at - toe).length();
                    let along = i.abs_diff(j) as f64 * self.step;
                    // Not neighbours: the way along the road is much longer than the way across.
                    if along > 1.7 * (b.at - a.at).length() && along > 2.0 * widest.min(40.0) {
                        let there = usize::from((toe - b.at).dot(Point::direction(b.angle).left()) < 0.0);
                        let over = self.crosses[j].reach[there] - away;
                        if over > worst.0 {
                            worst = (over, i as f64 * self.step);
                        }
                    }
                    j += (((away - widest) / self.step) as usize).max(1);
                }
            }
        }
        worst
    }

    /// The part of the road on which one could overtake, for both directions together
    pub fn overtaking(&self) -> f64 {
        let need = passing(self.road.design.speed);
        let can = |i: usize| [true, false].iter().filter(|f| self.sees(i, **f, EYE, need) >= need).count();
        (0..self.poses.len()).map(can).sum::<usize>() as f64 / (2 * self.poses.len()) as f64
    }

    pub fn check(&self) -> Vec<Finding> {
        let (road, d) = (self.road, &self.road.design);
        let feet = |m: f64| format!("{:.0} ft", m / FOOT);
        let percent = |r: f64| format!("{:.2} %", 100.0 * r);
        let mut all = Vec::new();
        let mut add = |what, clause, must, kept, asked: String, found: String, station| {
            all.push(Finding { what, clause, must, kept, asked, found, station });
        };
        // From above
        let arcs: Vec<(f64, f64, f64)> = road
            .plan
            .elements
            .iter()
            .zip(&road.plan.stations)
            .filter(|(e, _)| e.from == e.to && e.from != 0.0)
            .map(|(e, s)| (e.from, *s, s + e.length))
            .collect();
        if let Some((k, from, _)) = arcs.iter().max_by(|a, b| a.0.abs().total_cmp(&b.0.abs())) {
            let kept = 1.0 / k.abs() >= d.radius - 1e-6;
            add("Radius of curves", "WSDOT Exhibit 1250-5, -6", true, kept, format!("at least {}", feet(d.radius)), feet(1.0 / k.abs()), Some(*from));
            let lacks = |a: &(f64, f64, f64)| method_5(d.speed, 1.0 / a.0.abs(), d.bank) - d.banked(a.0);
            let worst = arcs.iter().max_by(|a, b| lacks(a).total_cmp(&lacks(b))).expect("there is one");
            let steepest = arcs.iter().map(|a| d.banked(a.0)).fold(0.0, f64::max);
            let kept = lacks(worst) < 0.005 && steepest <= d.bank + 1e-9;
            let asked = format!("as AASHTO's method 5, to half a percent, and at most {}", percent(d.bank));
            add("Banking of curves", "WSDOT 1250.03", true, kept, asked, format!("{} at the sharpest", percent(steepest)), Some(worst.1));
        }
        let spirals = road.plan.elements.iter().zip(&road.plan.stations).filter(|(e, _)| e.from != e.to);
        if let Some((e, s)) = spirals.min_by(|a, b| a.0.length.total_cmp(&b.0.length)) {
            let kept = e.length >= d.spiral - 1e-6;
            add(
                "Length over which banking begins",
                "WSDOT Exhibit 1250-8",
                true,
                kept,
                format!("at least {} for a lane of 12 ft, widening not counted", feet(d.spiral)),
                feet(e.length),
                Some(*s),
            );
        }
        let shortest = road.plan.spans.iter().min_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
        if let Some((from, to)) = shortest {
            let few = road.plan.spans.iter().filter(|s| s.1 - s.0 < 500.0 * FOOT).count();
            let found = format!("{} at the shortest, {few} of {} are shorter", feet(to - from), road.plan.spans.len());
            add("Length of curves", "WSDOT 1210.02(3)", false, few == 0, "at least 500 ft".into(), found, Some(*from));
        }
        let mut broken = Vec::new();
        for (i, w) in road.plan.spans.windows(2).enumerate() {
            if arcs[i].0 * arcs[i + 1].0 > 0.0 && w[1].0 - w[0].1 < 200.0 * FOOT {
                broken.push((w[0].1, w[1].0 - w[0].1));
            }
        }
        let found = if broken.is_empty() { "none".into() } else { format!("{}", broken.len()) };
        let at = broken.first().map(|b| b.0);
        add("Curves to the same side close together", "Montana 3.3.8", false, broken.is_empty(), "200 ft between them".into(), found, at);

        // From the side
        let g = &road.grades;
        let (steepest, at) = self.least(|i| -g.slope(i as f64 * self.step).abs());
        let steepest = g.slopes.iter().fold(-steepest, |m, s| m.max(s.abs()));
        let kept = steepest <= d.grade + 1e-9;
        add("Grade", "WSDOT Exhibit 1220-2, mountains", true, kept, format!("at most {}", percent(d.grade)), percent(steepest), Some(at));
        let flattest = g.slopes.iter().map(|s| s.abs()).fold(f64::INFINITY, f64::min);
        add("Grade, for water to run off", "Montana 4.3.2", false, flattest >= 0.005, "at least 0.5 %".into(), percent(flattest), None);
        for (what, clause, sign, rate) in
            [("Curves over crests", "WSDOT 1260.03(2)", -1.0, d.crest), ("Curves through sags", "WSDOT 1260.03(3)", 1.0, d.sag)]
        {
            // K: how many feet a curve needs for each percent
            let k = |bend: f64, length: f64| length / FOOT / (100.0 * bend);
            let of = g.vertices.iter().zip(g.slopes.windows(2)).filter(|(_, s)| sign * (s[1] - s[0]) > 1e-9);
            let worst = of.map(|(v, s)| (k(sign * (s[1] - s[0]), v.length), v.station)).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((worst, at)) = worst {
                let least = k(rate, 1.0);
                let asked = format!("at least {least:.0} ft for each percent");
                add(what, clause, true, worst >= least - 1e-6, asked, format!("{worst:.1}"), Some(at));
            }
        }
        if let Some(v) = g.vertices.iter().min_by(|a, b| a.length.total_cmp(&b.length)) {
            let kept = v.length >= d.shortest - 1e-6;
            let asked = format!("at least {}", feet(d.shortest));
            add("Length of curves in the profile", "WSDOT 1220.02(2)", true, kept, asked, feet(v.length), Some(v.station));
        }
        let between = |v: &[crate::grades::Vertex]| v[1].station - v[0].station - 0.5 * (v[0].length + v[1].length);
        let gap = g.vertices.windows(2).map(between).fold(f64::INFINITY, f64::min);
        if gap.is_finite() {
            add("Curves in the profile do not overlap", "geometry", true, gap >= -1e-6, "0 ft between them".into(), feet(gap.max(0.0)), None);
        }

        // Together, in the ground
        let most = 3.0 * d.sight;
        let (sight, at) = self.least(|i| self.sees(i, true, THING, most).min(self.sees(i, false, THING, most)));
        let asked = format!("something of 2 ft, {} ahead", feet(d.sight));
        add("What a driver sees", "WSDOT 1260.03", true, sight >= d.sight - 0.05, asked, feet(sight), Some(at));
        let (reach, at) = self.least(|i| -self.crosses[i].reach[0].max(self.crosses[i].reach[1]));
        let open = self.crosses.iter().position(|c| c.open.contains(&true)).map(|i| i as f64 * self.step);
        let found = if open.is_some() { format!("not within {REACH} m") } else { format!("{:.1} m", -reach) };
        add("Slopes reach the ground", "geometry", true, open.is_none(), format!("within {REACH} m"), found, open.or(Some(at)));
        let (over, at) = self.overlap();
        let found = if over > 0.0 { format!("{over:.1} m too close") } else { "none overlap".into() };
        add("Slopes of different legs", "geometry", true, over <= 0.5, "do not overlap".into(), found, Some(at));
        let miss = (g.height(road.plan.length()) - self.terrain.height(self.poses[self.poses.len() - 1].at)).abs();
        add("Both ends meet the ground", "geometry", true, miss < 1e-6, "0 m".into(), format!("{miss:.6} m"), None);
        all
    }
}

/// How far one must see to overtake (WSDOT Exhibit 1260-10), in metres
pub fn passing(speed: u32) -> f64 {
    FOOT * [450.0, 500.0, 550.0, 600.0, 700.0, 800.0, 900.0, 1000.0][of_speed(speed)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grades::Vertex;
    use crate::plan::{Curve, point};

    fn road(curves: &[Curve], to: Point, grades: impl Fn(f64) -> Grades) -> Road {
        let design = Design::new(25, false).unwrap();
        let plan = Plan::new(point(100.0, 500.0), curves, to).unwrap();
        let grades = grades(plan.length());
        Road { design, plan, grades }
    }

    fn flat(z: f64) -> impl Fn(f64) -> Grades {
        move |length| Grades { start: z, length, slopes: vec![0.0], vertices: vec![] }
    }

    fn broken(road: &Road, terrain: &Terrain) -> Vec<&'static str> {
        Finished::new(road, terrain).check().iter().filter(|f| f.must && !f.kept).map(|f| f.what).collect()
    }

    #[test]
    fn a_crest_hides_what_is_behind_it() {
        let ridge = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |p| 50.0 - 0.1 * (p.x - 500.0).abs());
        // 10 % up and down over a parabola of 100 m
        let crest = |length: f64| {
            move |all: f64| Grades { start: 10.0, length: all, slopes: vec![0.1, -0.1], vertices: vec![Vertex { station: 0.5 * all, length }] }
        };
        let road = road(&[], point(900.0, 500.0), crest(100.0));
        let finished = Finished::new(&road, &ridge);
        // Eyes h1 and a thing h2 high see each other over a parabola as far as sqrt(2 h1 / rate) + sqrt(2 h2 / rate).
        let rate = 0.2 / 100.0;
        let far = (2.0 * EYE / rate).sqrt() + (2.0 * THING / rate).sqrt();
        let least = finished.least(|i| finished.sees(i, true, THING, 200.0)).0;
        assert!((least - far).abs() < 6.0, "{least} {far}");
        assert_eq!(broken(&road, &ridge), Vec::<&str>::new());
        let steep = super::tests::road(&[], point(900.0, 500.0), crest(60.0));
        assert_eq!(broken(&steep, &ridge), ["Curves over crests", "What a driver sees"]);
    }

    #[test]
    fn a_hill_inside_a_curve_is_cut_until_one_sees_enough() {
        let hill = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |p| 50.0 + 30.0 * (-((p.x - 500.0).powi(2) + (p.y - 545.0).powi(2)) / 800.0).exp());
        let curve = Curve { centre: point(500.0, 550.0), radius: 60.0, left: true, spiral: 41.148 };
        let mut road = road(&[curve], point(500.0 + 60.0, 950.0), |l| flat(50.0)(l));
        // As far as one sees over a curve of 60 m with slopes right beside the ditch is not enough here.
        road.design.sight = 100.0;
        let least = |road: &Road| {
            let f = Finished::new(road, &hill);
            f.least(|i| f.sees(i, true, THING, 150.0).min(f.sees(i, false, THING, 150.0))).0
        };
        let enough = least(&road);
        if std::env::var("T").is_ok() {
            let f = Finished::new(&road, &hill);
            for i in 0..f.poses.len() {
                println!("{} {:.4} {:.0} {:.0}", i, f.poses[i].curvature, f.sees(i, true, THING, 150.0), f.sees(i, false, THING, 150.0));
            }
        }
        assert!((95.0..130.0).contains(&enough), "{enough}");
        // If nobody cares about the view, the slopes begin right beside the ditch.
        road.design.sight = 1.0;
        assert!(least(&road) < 75.0, "{}", least(&road));
    }

    #[test]
    fn sight_is_measured_along_the_lane() {
        // The sharpest curve, half a circle, with slopes that begin right beside the ditch
        let level = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |_| 90.0);
        let radius = 135.0 * FOOT;
        let curve = Curve { centre: point(500.0, 550.0), radius, left: true, spiral: 41.148 };
        let mut road = road(&[curve], point(100.0, 600.0), |l| flat(50.0)(l));
        road.design.sight = 1.0;
        let f = Finished::new(&road, &level);
        // From the middle of the inside lane to where the slope is as high as the line of sight halfway
        let [inside, _] = Side::both(&road.design, &road.plan.at(0.5 * road.plan.length()));
        let lane = inside.rise * 0.5 * road.design.shape.lane / inside.edge;
        let away = inside.edge + road.design.shape.ditch + lane + 0.5 * (EYE + THING) - inside.rise - 0.5 * road.design.shape.lane;
        // The formula of WSDOT Exhibit 1260-8, with the radius of that lane
        let of_lane = radius - 0.5 * road.design.shape.lane;
        let far = of_lane / 28.65 * ((of_lane - away) / of_lane).acos().to_degrees();
        let least = f.least(|i| f.sees(i, false, THING, 200.0)).0;
        assert!((least / far - 1.0).abs() < 0.015, "{least} {far}");
    }

    #[test]
    fn a_slope_may_reach_the_ground_at_the_last_metre() {
        // A fill of 33 m on level ground ends 4.9 + 49.5 m beside the road, one of 36.6 m ends at 59.8 m, and one of 37 m would need 60.4 m.
        let level = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |_| 100.0);
        let slopes = |deep: f64| {
            let road = road(&[], point(900.0, 500.0), flat(100.0 + deep));
            let all = Finished::new(&road, &level).check();
            let f = all.iter().find(|f| f.what == "Slopes reach the ground").unwrap();
            (f.kept, f.found.clone())
        };
        assert_eq!(slopes(33.0), (true, "54.4 m".into()));
        assert_eq!(slopes(36.6), (true, "59.8 m".into()));
        assert_eq!(slopes(37.0), (false, "not within 60 m".into()));
    }

    #[test]
    fn legs_that_are_too_close_are_found() {
        let level = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |_| 200.0);
        let hairpin = |radius: f64| {
            let curve = Curve { centre: point(800.0, 500.0 + radius), radius, left: true, spiral: 41.148 };
            road(&[curve], point(100.0, 500.0 + 2.0 * radius + 1.0), |l| flat(230.0)(l))
        };
        let over = |radius: f64| Finished::new(&hairpin(radius), &level).overlap().0;
        assert!(over(150.0) < 0.0, "{}", over(150.0));
        // On a fill of 30 m, slopes reach 50 m to each side, but the legs are only 91 m apart.
        assert!(over(45.0) > 0.0, "{}", over(45.0));
    }
}
