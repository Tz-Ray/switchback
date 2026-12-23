//! The road seen from above: straight lines, circular arcs, and between them spirals, along which the curvature changes evenly
//! (clothoids), so that a driver can turn the wheel steadily.
//!
//! Usually a road is described by the points where its straight lines would meet. In a hairpin they never meet. So here a curve is
//! given by the centre of its circle, its radius and the side it turns to. The straight lines are then the common tangents of
//! neighbouring circles, and those exist for every angle.

use std::f64::consts::{PI, TAU};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub const fn point(x: f64, y: f64) -> Point {
    Point { x, y }
}

impl Add for Point {
    type Output = Point;
    fn add(self, o: Point) -> Point {
        point(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Point {
    type Output = Point;
    fn sub(self, o: Point) -> Point {
        point(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for Point {
    type Output = Point;
    fn mul(self, f: f64) -> Point {
        point(self.x * f, self.y * f)
    }
}

impl Point {
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub fn direction(angle: f64) -> Point {
        point(angle.cos(), angle.sin())
    }

    /// Turned to the left by a right angle
    pub fn left(self) -> Point {
        point(-self.y, self.x)
    }

    pub fn dot(self, o: Point) -> f64 {
        self.x * o.x + self.y * o.y
    }
}

/// Where the road is at some place, and which way it goes. Angles are in radians, anticlockwise from the x axis (east). Curvature is one over the
/// radius, positive where the road turns left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: Point,
    pub angle: f64,
    pub curvature: f64,
    /// How far to the left of the road (negative: to the right) drivers near here look past, on their way to what they must see. 0 where
    /// nobody has looked, see `Plan::watched`
    pub view: f64,
}

/// A piece of road on which the curvature changes evenly from one end to the other: a line, an arc or a spiral.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Element {
    pub length: f64,
    pub from: f64,
    pub to: f64,
}

/// Abscissas and weights of Gauss and Legendre's rule with eight points on -1..1, one half of them
const GAUSS: [(f64, f64); 4] = [
    (0.183_434_642_495_649_8, 0.362_683_783_378_362),
    (0.525_532_409_916_329, 0.313_706_645_877_887_3),
    (0.796_666_477_413_626_7, 0.222_381_034_453_374_48),
    (0.960_289_856_497_536_2, 0.101_228_536_290_376_26),
];

impl Element {
    pub fn curvature(&self, s: f64) -> f64 {
        if self.length > 0.0 { self.from + (self.to - self.from) * s / self.length } else { self.from }
    }

    /// How far the road has turned after `s` metres
    pub fn turn(&self, s: f64) -> f64 {
        0.5 * s * (self.from + self.curvature(s))
    }

    /// Where the road is after `s` metres, if it starts at the origin along the x axis. There are formulas for the circle and, with
    /// Fresnel's integrals, for the spiral, but they lose digits where the curvature is nearly the same everywhere. The rule of Gauss
    /// does not, and with eight points for each half radian it is exact to the last digits.
    fn offset(&self, s: f64) -> Point {
        let most = s.abs() * self.from.abs().max(self.curvature(s).abs());
        let parts = (most / 0.5).ceil().max(1.0);
        let half = 0.5 * s / parts;
        let mut sum = Point::default();
        for part in 0..parts as usize {
            let middle = half * (2 * part + 1) as f64;
            for (x, weight) in GAUSS {
                for at in [middle - half * x, middle + half * x] {
                    sum = sum + Point::direction(self.turn(at)) * weight;
                }
            }
        }
        sum * half
    }

    /// The pose after `s` metres from this one
    pub fn go(&self, start: Pose, s: f64) -> Pose {
        let o = self.offset(s);
        let u = Point::direction(start.angle);
        Pose { at: start.at + u * o.x + u.left() * o.y, angle: start.angle + self.turn(s), curvature: self.curvature(s), view: 0.0 }
    }
}

/// A curve of the road
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub centre: Point,
    pub radius: f64,
    pub left: bool,
    /// The length of the spiral at each end
    pub spiral: f64,
}

impl Curve {
    /// How much a spiral moves things: the straight line passes the circle at a distance (`shift`), and the spiral begins some way before
    /// the point nearest to the centre (`ahead`).
    fn spiral(&self) -> (f64, f64, f64) {
        let turn = 0.5 * self.spiral / self.radius;
        let end = Element { length: self.spiral, from: 0.0, to: 1.0 / self.radius }.offset(self.spiral);
        (end.y - self.radius * (1.0 - turn.cos()), end.x - self.radius * turn.sin(), turn)
    }

    /// By how much more than the radius the centre is away from the straight lines before and after the curve
    pub fn shift(&self) -> f64 {
        self.spiral().0
    }

    fn sign(&self) -> f64 {
        if self.left { 1.0 } else { -1.0 }
    }
}

/// What does not fit in a plan
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Misfit {
    /// No line touches the curve with this number and the one before it on the right sides: one circle is inside the other, or they overlap.
    NoTangent(usize),
    /// The spirals of the curve and of its neighbour would overlap by so many metres on the line before the curve with this number.
    ShortLine(usize, f64),
    /// The two spirals of a curve turn further than all of it should, by so many radians.
    ShortArc(usize, f64),
}

/// A road from above
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub elements: Vec<Element>,
    /// The pose at the start of each element, and at the end of the road
    pub poses: Vec<Pose>,
    /// How far from the start of the road each element begins, and the length of the road
    pub stations: Vec<f64>,
    /// How long the straight lines and the arcs are, in turn, without the spirals between them. None is below 0.
    pub room: Vec<f64>,
    /// The stations where each curve begins and ends, with its spirals
    pub spans: Vec<(f64, f64)>,
}

/// No curve turns by more than this.
const LOOP: f64 = 1.7 * PI;

impl Plan {
    /// Goes from one point through all curves to another.
    pub fn new(from: Point, curves: &[Curve], to: Point) -> Result<Plan, Misfit> {
        let shapes: Vec<(f64, f64, f64)> = curves.iter().map(Curve::spiral).collect();
        // A point is a circle without radius. The centre lies to the left of the line by `side`.
        let circle = |i: usize| match i {
            0 => (from, 0.0, 0.0),
            i if i > curves.len() => (to, 0.0, 0.0),
            i => (curves[i - 1].centre, curves[i - 1].sign() * (curves[i - 1].radius + shapes[i - 1].0), shapes[i - 1].1),
        };
        // The straight lines: angle and length, already without what the spirals take
        let mut lines = Vec::with_capacity(curves.len() + 1);
        for i in 0..=curves.len() {
            let ((a, side_a, ahead_a), (b, side_b, ahead_b)) = (circle(i), circle(i + 1));
            let (way, across) = (b - a, side_b - side_a);
            let square = way.dot(way) - across * across;
            if square <= 0.0 {
                return Err(Misfit::NoTangent(i));
            }
            let along = square.sqrt();
            lines.push((way.y.atan2(way.x) - across.atan2(along), along - ahead_a - ahead_b));
        }
        let mut plan = Plan {
            elements: Vec::new(),
            poses: vec![Pose { at: from, angle: lines[0].0, curvature: 0.0, view: 0.0 }],
            stations: vec![0.0],
            room: Vec::new(),
            spans: Vec::new(),
        };
        for (i, &(angle, length)) in lines.iter().enumerate() {
            if length < -1e-9 {
                return Err(Misfit::ShortLine(i, -length));
            }
            plan.room.push(length);
            plan.push(Element { length: length.max(0.0), from: 0.0, to: 0.0 });
            if let (Some(curve), Some((next, _))) = (curves.get(i), lines.get(i + 1)) {
                let sign = curve.sign();
                let turn = (sign * (next - angle)).rem_euclid(TAU);
                // Nobody drives in full circles: that is a curve which should turn a little to the other side.
                let turn = if turn > LOOP { turn - TAU } else { turn };
                let arc = turn - 2.0 * shapes[i].2;
                if arc < 0.0 {
                    return Err(Misfit::ShortArc(i, -arc));
                }
                plan.room.push(arc * curve.radius);
                let k = sign / curve.radius;
                let begin = plan.length();
                plan.push(Element { length: curve.spiral, from: 0.0, to: k });
                plan.push(Element { length: arc * curve.radius, from: k, to: k });
                plan.push(Element { length: curve.spiral, from: k, to: 0.0 });
                plan.spans.push((begin, plan.length()));
            }
        }
        Ok(plan)
    }

    fn push(&mut self, element: Element) {
        if element.length > 0.0 {
            let last = *self.poses.last().expect("there is a start");
            self.poses.push(element.go(last, element.length));
            self.stations.push(self.length() + element.length);
            self.elements.push(element);
        }
    }

    pub fn length(&self) -> f64 {
        *self.stations.last().expect("there is a start")
    }

    /// The pose so many metres from the start
    pub fn at(&self, station: f64) -> Pose {
        let i = self.stations.partition_point(|s| *s <= station).clamp(1, self.elements.len()) - 1;
        self.elements[i].go(self.poses[i], station - self.stations[i])
    }

    /// The same, for a road on which one must see so far
    pub fn watched(&self, station: f64, sight: f64) -> Pose {
        let pose = self.at(station);
        let begins = self.stations.partition_point(|s| *s <= station - sight).max(1) - 1;
        // On a straight line there is nothing to look past.
        if self.elements[begins].to == 0.0 && self.elements[begins].from == 0.0 && self.stations[begins + 1] >= station + sight {
            return pose;
        }
        Pose { view: view(&pose, |s| self.at(s).at, station, self.length(), sight), ..pose }
    }
}

/// The line of sight that passes a place at the greatest distance: some drivers are further behind it, some closer.
fn view(pose: &Pose, at: impl Fn(f64) -> Point, station: f64, length: f64, sight: f64) -> f64 {
    let forward = Point::direction(pose.angle);
    let mut most: f64 = 0.0;
    for behind in [0.3, 0.5, 0.7] {
        let eye = at((station - behind * sight).max(0.0)) - pose.at;
        let thing = at((station + (1.0 - behind) * sight).min(length)) - pose.at;
        let (a, b) = (eye.dot(forward), thing.dot(forward));
        // If the road turns back within sight, the place where the line crosses may not be between them. Then the middle is good enough.
        let part = if a < 0.0 && b > 0.0 { a / (a - b) } else { 0.5 };
        let past = (eye + (thing - eye) * part).dot(forward.left());
        if past.abs() > most.abs() {
            most = past;
        }
    }
    most
}

/// Places of equal distance, about `spacing`, along a line of points as on a map, with its corners rounded a little, for a road on which one
/// must see so far
pub fn along(line: &[Point], spacing: f64, sight: f64) -> (Vec<Pose>, f64) {
    let mut lengths = vec![0.0];
    for w in line.windows(2) {
        lengths.push(lengths[lengths.len() - 1] + (w[1] - w[0]).length());
    }
    let total = lengths[lengths.len() - 1];
    let on = |s: f64| {
        let i = lengths.partition_point(|l| *l <= s).clamp(1, line.len() - 1);
        line[i - 1] + (line[i] - line[i - 1]) * ((s - lengths[i - 1]) / (lengths[i] - lengths[i - 1]).max(1e-9))
    };
    let count = (total / spacing).ceil() as usize + 1;
    let step = total / (count - 1) as f64;
    // Each place is the mean of what is up to 15 metres before and behind it.
    let round = |s: f64| {
        let far = 15.0_f64.min(s).min(total - s);
        (-5..=5).map(|i| on(s + far * f64::from(i) / 5.0)).fold(point(0.0, 0.0), |a, b| a + b) * (1.0 / 11.0)
    };
    let pose = |i: usize| {
        let s = i as f64 * step;
        let (a, m, b) = (round((s - 12.0).max(0.0)), round(s), round((s + 12.0).min(total)));
        let (u, v) = (m - a, b - m);
        let turn = (u.x * v.y - u.y * v.x).atan2(u.dot(v));
        let ends = i == 0 || i == count - 1;
        let curvature = if ends { 0.0 } else { 2.0 * turn / (u.length() + v.length()) };
        let pose = Pose { at: m, angle: (b - a).y.atan2((b - a).x), curvature, view: 0.0 };
        Pose { view: view(&pose, round, s, total, sight), ..pose }
    };
    ((0..count).map(pose).collect(), step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn near(a: f64, b: f64, tolerance: f64) {
        assert!((a - b).abs() <= tolerance, "{a} and {b}");
    }

    fn close(a: Point, b: Point) {
        assert!((a - b).length() < 1e-9, "{a:?} and {b:?}");
    }

    /// Fresnel's integrals from their power series, which is a second way to the same place
    fn fresnel(length: f64, sharpness: f64) -> Point {
        let (mut x, mut y, mut term) = (0.0, 0.0, length);
        let half = 0.5 * sharpness * length * length;
        for n in 0..40 {
            let part = term / (2 * n + 1) as f64;
            match n % 4 {
                0 => x += part,
                1 => y += part,
                2 => x -= part,
                _ => y -= part,
            }
            term *= half / (n + 1) as f64;
        }
        point(x, y)
    }

    #[test]
    fn a_spiral_is_where_fresnel_says() {
        for (length, radius) in [(30.0, 1000.0), (60.0, 120.0), (40.0, 15.0), (100.0, 25.0)] {
            let spiral = Element { length, from: 0.0, to: 1.0 / radius };
            close(spiral.offset(length), fresnel(length, 1.0 / (radius * length)));
            close(spiral.offset(0.4 * length), fresnel(0.4 * length, 1.0 / (radius * length)));
        }
    }

    #[test]
    fn an_arc_is_a_circle() {
        let start = Pose { at: point(3.0, 4.0), angle: 1.0, curvature: 0.02, view: 0.0 };
        let arc = Element { length: 300.0, from: 0.02, to: 0.02 };
        let centre = start.at + Point::direction(1.0).left() * 50.0;
        for s in [10.0, 150.0, 300.0] {
            let p = arc.go(start, s);
            near((p.at - centre).length(), 50.0, 1e-9);
            near(p.angle, 1.0 + s / 50.0, 1e-12);
        }
    }

    fn check(plan: &Plan, from: Point, to: Point) {
        close(plan.poses[0].at, from);
        close(plan.at(plan.length()).at, to);
        // Nothing jumps: neither the place nor the direction nor the curvature
        for i in 1..plan.elements.len() {
            let before = plan.elements[i - 1].go(plan.poses[i - 1], plan.elements[i - 1].length);
            close(before.at, plan.poses[i].at);
            near(before.angle, plan.poses[i].angle, 1e-9);
            near(plan.elements[i - 1].to, plan.elements[i].from, 1e-12);
        }
    }

    #[test]
    fn goes_through_curves_to_the_end() {
        let curves = [
            Curve { centre: point(400.0, 200.0), radius: 150.0, left: true, spiral: 40.0 },
            Curve { centre: point(700.0, 900.0), radius: 200.0, left: false, spiral: 50.0 },
            Curve { centre: point(1500.0, 700.0), radius: 90.0, left: true, spiral: 30.0 },
        ];
        let (from, to) = (point(0.0, 0.0), point(2000.0, 1000.0));
        let plan = Plan::new(from, &curves, to).unwrap();
        assert_eq!(plan.elements.len(), 13);
        check(&plan, from, to);
        // The arcs lie on their circles.
        for (i, c) in curves.iter().enumerate() {
            near((plan.poses[4 * i + 2].at - c.centre).length(), c.radius, 1e-9);
            near((plan.poses[4 * i + 3].at - c.centre).length(), c.radius, 1e-9);
        }
    }

    #[test]
    fn a_hairpin_is_a_curve_like_any_other() {
        // Turns by exactly half a circle, where the lines never meet, and by a little less and more
        for lean in [-0.3, -1e-9, 0.0, 1e-9, 0.3] {
            let curve = Curve { centre: point(500.0, 30.0), radius: 20.0, left: true, spiral: 15.0 };
            // Both lines are parallel if each touches the circle, moved outwards by what the spiral needs.
            let side = curve.radius + curve.spiral().0;
            let (from, to) = (point(0.0, 30.0 - side), point(0.0, 30.0 + side + 500.0 * lean));
            let plan = Plan::new(from, &[curve], to).unwrap();
            check(&plan, from, to);
            let turned: f64 = plan.elements.iter().map(|e| e.turn(e.length)).sum();
            near(turned - PI, -lean.atan(), 0.01);
        }
    }

    #[test]
    fn a_curve_hides_what_the_manual_says() {
        // With 305 feet of sight, the line passes 25.6 feet inside a lane with a radius of 450 feet (the formula of WSDOT Exhibit 1260-8).
        let curve = Curve { centre: point(200.0, 137.5), radius: 137.16, left: true, spiral: 1.0 };
        let plan = Plan::new(point(0.0, 0.0), &[curve], point(337.0, 400.0)).unwrap();
        let (sight, middle) = (305.0 * 0.3048, 0.5 * plan.length() - 30.0);
        near(plan.watched(middle, sight).view, 25.6 * 0.3048, 0.02);
        assert_eq!(plan.watched(50.0, sight).view, 0.0);
        // Shortly before the curve there is something to look past, although the road is still straight.
        let before = plan.watched(plan.spans[0].0 - 10.0, sight);
        assert!(before.curvature == 0.0 && before.view > 1.0, "{before:?}");
    }

    #[test]
    fn says_what_does_not_fit() {
        let curve = |x, y, left| Curve { centre: point(x, y), radius: 100.0, left, spiral: 40.0 };
        let (from, to) = (point(0.0, 0.0), point(1000.0, 0.0));
        assert_eq!(Plan::new(from, &[curve(50.0, 0.0, true)], to), Err(Misfit::NoTangent(0)));
        assert_eq!(Plan::new(from, &[curve(400.0, 300.0, true), curve(500.0, 300.0, false)], to), Err(Misfit::NoTangent(1)));
        assert!(matches!(Plan::new(from, &[curve(101.5, 0.0, false)], to), Err(Misfit::ShortLine(0, _))));
        // A line that is nearly straight has no room for two spirals.
        assert!(matches!(Plan::new(from, &[curve(500.0, 99.0, true)], to), Err(Misfit::ShortArc(0, _))));
    }
}
