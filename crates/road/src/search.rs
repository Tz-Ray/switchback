//! Finds a first line for a road, without a hint. It puts together short arcs and straight pieces, each of which a car could follow, and
//! keeps the cheapest way to each place, direction and height that it gets to. So what comes out is already a road with curves and grades,
//! only a rough one.

use crate::layout::Task;
use crate::plan::{Curve, Plan, Point};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::f64::consts::{PI, TAU};
use std::hash::{BuildHasherDefault, Hasher};

/// Places closer than this are the same place, in metres; the same for heights above the ground. Directions are divided into so many.
const PLACE: f64 = 20.0;
const LIFT: f64 = 2.5;
const LIFTS: i32 = 8;
const LAYERS: usize = 2 * LIFTS as usize + 1;
const DIRECTIONS: usize = 24;
/// A piece of road
const PIECE: f64 = 30.0;

#[derive(Clone, Copy)]
struct Node {
    at: Point,
    angle: f64,
    z: f64,
    cost: f64,
    /// Where it came from, and how that piece was curved: 0, or a radius that is positive to the left
    before: u32,
    radius: f64,
    /// 0 where a curve to either side may begin. During a curve to the left and one piece after it 2 and 1, to the right -2 and -1
    bend: i8,
}

/// Fast and simple, for keys that are small numbers
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.write_u64(u64::from(*b)));
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type Map<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;

struct Open {
    least: f64,
    cost: f64,
    node: u32,
}

impl Ord for Open {
    fn cmp(&self, o: &Open) -> Ordering {
        o.least.total_cmp(&self.least)
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Open) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl PartialEq for Open {
    fn eq(&self, o: &Open) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Open {}

/// The ground across a straight road, looked at in a few places only
struct Rough {
    /// How much higher than in the middle it is to the left and to the right
    ground: [[f64; Rough::PLACES]; 2],
}

impl Rough {
    const PLACES: usize = 16;
    const SPACING: f64 = 3.5;

    fn new(task: &Task, at: Point, angle: f64) -> Rough {
        let (left, middle) = (Point::direction(angle).left(), task.terrain.height(at));
        let side = |sign: f64| std::array::from_fn(|i| task.terrain.height(at + left * (sign * (i as f64 + 0.5) * Rough::SPACING)) - middle);
        Rough { ground: [side(1.0), side(-1.0)] }
    }

    /// The areas of cut and fill for a road so much above the ground in the middle
    fn areas(&self, task: &Task, lift: f64) -> (f64, f64) {
        let shape = &task.design.shape;
        let edge = shape.lane + shape.shoulder;
        let mut areas = (0.0, 0.0);
        for side in &self.ground {
            let up = side[(edge / Rough::SPACING) as usize] > lift;
            for (i, ground) in side.iter().enumerate() {
                let beyond = (i as f64 + 0.5) * Rough::SPACING - edge;
                let slope = if up { (beyond - shape.ditch).max(0.0) / shape.cut } else { -beyond.max(0.0) / shape.fill };
                let over = ground - lift - slope;
                if beyond > 0.0 && (over > 0.0) != up {
                    break;
                }
                if over > 0.0 {
                    areas.0 += over * Rough::SPACING;
                } else {
                    areas.1 -= over * Rough::SPACING;
                }
            }
        }
        areas
    }
}

pub struct Search<'a> {
    pub task: &'a Task<'a>,
    /// Costs of earthworks for a metre of road at a place, in a direction and at each lift
    earth: Vec<[f32; LAYERS]>,
    /// Where in `earth` those of a place and a direction are, once they are known
    known: Vec<u32>,
    /// Places where other roads have been found already, and how much more it costs to use them again
    used: Vec<f32>,
    pub looked_at: usize,
    /// What the way from a place at a lift to the end costs at least, for a car that can turn on the spot
    guide: Vec<f32>,
    columns: usize,
    rows: usize,
    /// What the last one costs, roughly
    pub found: f64,
    /// How much more than its due the way that is left counts. Above 1, the search heads for the end more directly, but what it finds can be
    /// so many times dearer than the cheapest.
    pub haste: f64,
    /// The part of the allowed grade that is used, which leaves something for the rounding of crests and sags
    pub gentler: f64,
}

impl<'a> Search<'a> {
    pub fn new(task: &'a Task<'a>) -> Search<'a> {
        let far = (task.terrain.far() - task.terrain.corner) * (1.0 / PLACE);
        let (columns, rows) = (far.x as usize + 1, far.y as usize + 1);
        let known = vec![u32::MAX; columns * rows * DIRECTIONS / 2];
        Search {
            task,
            earth: Vec::new(),
            known,
            used: vec![0.0; columns * rows],
            looked_at: 0,
            guide: Vec::new(),
            columns,
            rows,
            found: 0.0,
            haste: 1.0,
            gentler: 0.95,
        }
    }

    /// The number of a place, counted from the corner of the terrain row by row
    fn place(&self, at: Point) -> usize {
        let from = (at - self.task.terrain.corner) * (1.0 / PLACE);
        (from.y as usize).min(self.rows - 1) * self.columns + (from.x as usize).min(self.columns - 1)
    }

    fn middle(&self, place: usize) -> Point {
        self.task.terrain.corner + Point { x: (place % self.columns) as f64 + 0.5, y: (place / self.columns) as f64 + 0.5 } * PLACE
    }

    fn direction(angle: f64) -> usize {
        (angle.rem_euclid(TAU) / TAU * DIRECTIONS as f64).round() as usize % DIRECTIONS
    }

    fn earthworks(&mut self, at: Point, angle: f64, lift: f64) -> f64 {
        let place = self.place(at);
        // It makes no difference in which direction a road is driven.
        let direction = Search::direction(angle) % (DIRECTIONS / 2);
        let which = place * (DIRECTIONS / 2) + direction;
        if self.known[which] == u32::MAX {
            self.known[which] = self.earth.len() as u32;
            let rough = Rough::new(self.task, self.middle(place), direction as f64 / DIRECTIONS as f64 * TAU);
            // Here nobody knows yet where earth will be missing or left over, so it has the price in the middle.
            let p = &self.task.prices;
            let earth = 0.5 * (p.borrow - p.waste);
            self.earth.push(std::array::from_fn(|i| {
                let (cut, fill) = rough.areas(self.task, (i as f64 - f64::from(LIFTS)) * LIFT);
                ((p.cut - earth * p.yields).max(0.0) * cut + (p.fill + earth) * fill) as f32
            }));
        }
        let table = &self.earth[self.known[which] as usize];
        let at = (lift / LIFT + f64::from(LIFTS)).clamp(0.0, f64::from(2 * LIFTS) - 1e-9);
        let (low, part) = (at as usize, at.fract());
        f64::from(table[low]) * (1.0 - part) + f64::from(table[low + 1]) * part
    }

    fn lift(z: f64, ground: f64) -> i32 {
        ((z - ground) / LIFT).round() as i32
    }

    /// Whether there can be a road at all, as far as one can tell without looking at curves. Takes most of the time of the first search.
    pub fn prepare(&mut self) -> bool {
        !self.guide.is_empty() || self.explore()
    }

    /// Fills the guide, from the end backwards: the cheapest ways for a car that can turn on the spot (Dijkstra). It stops where even that car
    /// would need far more than for the best way from the start. `false`: not even that car gets there.
    fn explore(&mut self) -> bool {
        struct Spot {
            place: usize,
            z: f64,
        }
        let task = self.task;
        let grade = self.gentler * task.design.grade;
        let layer = |place: usize, lift: i32| place * LAYERS + (lift + LIFTS) as usize;
        let grounds: Vec<f64> = (0..self.columns * self.rows).map(|p| task.terrain.height(self.middle(p))).collect();
        self.guide = vec![f32::INFINITY; self.columns * self.rows * LAYERS];
        // Four straight, four diagonal, and eight like a knight in chess
        let moves: Vec<(i64, i64)> =
            (-2..=2).flat_map(|x| (-2..=2).map(move |y| (x, y))).filter(|(x, y): &(i64, i64)| matches!(x * x + y * y, 1 | 2 | 5)).collect();
        let begin = self.place(task.from);
        let mut spots = vec![Spot { place: self.place(task.to), z: task.terrain.height(task.to) }];
        let mut open = BinaryHeap::from([Open { least: 0.0, cost: 0.0, node: 0 }]);
        let mut done = vec![false; self.guide.len()];
        let mut enough = f64::INFINITY;
        while let Some(Open { cost, node, .. }) = open.pop() {
            if cost > enough {
                break;
            }
            let Spot { place, z } = spots[node as usize];
            let lift = Search::lift(z, grounds[place]);
            if lift.abs() > LIFTS || std::mem::replace(&mut done[layer(place, lift)], true) {
                continue;
            }
            self.guide[layer(place, lift)] = cost as f32;
            if place == begin && lift == 0 {
                enough = 1.35 * cost;
            }
            for (dx, dy) in &moves {
                let (x, y) = ((place % self.columns) as i64 + dx, (place / self.columns) as i64 + dy);
                if x < 0 || y < 0 || x >= self.columns as i64 || y >= self.rows as i64 {
                    continue;
                }
                let next = y as usize * self.columns + x as usize;
                let (at, angle) = (self.middle(next), (*dy as f64).atan2(*dx as f64));
                let far = ((dx * dx + dy * dy) as f64).sqrt() * PLACE;
                for rise in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let height = z + rise * grade * far;
                    let lift = Search::lift(height, grounds[next]);
                    if lift.abs() > LIFTS || done[layer(next, lift)] {
                        continue;
                    }
                    let cost = cost + far * (task.paving + self.earthworks(at, angle, height - grounds[next]));
                    let known = &mut self.guide[layer(next, lift)];
                    if (cost as f32) < *known {
                        *known = cost as f32;
                        open.push(Open { least: cost, cost, node: spots.len() as u32 });
                        spots.push(Spot { place: next, z: height });
                    }
                }
            }
        }
        // What was seen but not settled may cost a little more than it should. It is not less than where this stopped.
        for (g, done) in self.guide.iter_mut().zip(&done) {
            if !done && g.is_finite() {
                *g = g.min(enough as f32);
            }
        }
        enough.is_finite()
    }

    /// The curves of the cheapest rough line from one end to the other
    pub fn run(&mut self) -> Option<Vec<Curve>> {
        let (task, design) = (self.task, &self.task.design);
        let (start, goal) = (task.terrain.height(task.from), task.terrain.height(task.to));
        if !self.prepare() {
            return None;
        }
        // Spirals make curves a little larger.
        let radius = design.radius + design.spiral * design.spiral / (24.0 * design.radius);
        let grade = self.gentler * design.grade;
        let reach = PIECE * 1.5;
        // What the way from here to the end costs at least, as far as the guide knows. Around it things are rounded, hence the neighbours.
        let (haste, guide) = (self.haste, std::mem::take(&mut self.guide));
        let rest = |place: usize, z: f64, ground: f64| {
            let lift = Search::lift(z, ground) + LIFTS;
            let near = &guide[place * LAYERS + (lift - 1).max(0) as usize..=place * LAYERS + (lift + 1).min(2 * LIFTS) as usize];
            haste * f64::from(near.iter().fold(f32::INFINITY, |least, g| least.min(*g)))
        };
        let mut nodes: Vec<Node> = Vec::new();
        let mut best: Map<u64, f64> = Map::default();
        let mut open = BinaryHeap::new();
        for i in 0..2 * DIRECTIONS {
            let angle = i as f64 / (2 * DIRECTIONS) as f64 * TAU;
            open.push(Open { least: 0.0, cost: 0.0, node: nodes.len() as u32 });
            nodes.push(Node { at: task.from, angle, z: start, cost: 0.0, before: u32::MAX, radius: 0.0, bend: 0 });
        }
        let key = |place: usize, n: &Node, ground: f64| {
            let bend = (n.bend + 2) as u64;
            let lift = (((n.z - ground) / LIFT).round() as i64 + i64::from(LIFTS)) as u64;
            (place as u64) << 24 | (Search::direction(n.angle) as u64) << 16 | lift << 8 | bend
        };
        while let Some(Open { cost, node, .. }) = open.pop() {
            let n = nodes[node as usize];
            if best.get(&key(self.place(n.at), &n, task.terrain.height(n.at))).is_some_and(|b| *b < cost) {
                continue; // a cheaper way to the same place has been found since
            }
            self.looked_at += 1;
            let left = task.to - n.at;
            let ahead = (left.y.atan2(left.x) - n.angle + PI).rem_euclid(TAU) - PI;
            if left.length() < reach && (n.z - goal).abs() < 0.5 * LIFT + grade * left.length() && ahead.abs() < PI / 3.0 {
                self.found = cost;
                self.remember(&nodes, node);
                self.guide = guide;
                return Some(self.curves(&nodes, node));
            }
            for curve in [0.0, radius, -radius, 2.5 * radius, -2.5 * radius] {
                if curve * f64::from(n.bend) < 0.0 {
                    continue; // between a curve to the left and one to the right there has to be room for their spirals
                }
                let bend = if curve == 0.0 { n.bend.signum() * (n.bend.abs() - 1).max(0) } else { 2 * curve.signum() as i8 };
                // Beginning a curve costs a little, so a road does not wind about for nothing.
                let begins = if curve != 0.0 && n.radius == 0.0 { 0.5 * PIECE * task.paving } else { 0.0 };
                let turn = if curve == 0.0 { 0.0 } else { PIECE / curve };
                let chord = if curve == 0.0 { PIECE } else { 2.0 * curve * (turn / 2.0).sin() };
                let at = n.at + Point::direction(n.angle + turn / 2.0) * chord;
                if !task.terrain.contains(at) {
                    continue;
                }
                let angle = n.angle + turn;
                let ground = task.terrain.height(at);
                let place = self.place(at);
                let extra = f64::from(self.used[place]);
                for rise in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let z = n.z + rise * grade * PIECE;
                    if (z - ground).abs() > LIFT * f64::from(LIFTS) {
                        continue;
                    }
                    let rest = rest(place, z, ground);
                    if rest.is_infinite() {
                        continue; // from there it does not go on
                    }
                    let cost = n.cost + begins + PIECE * (task.paving * (1.0 + extra) + self.earthworks(at, angle, z - ground));
                    let next = Node { at, angle, z, cost, before: node, radius: curve, bend };
                    let known = best.entry(key(place, &next, ground)).or_insert(f64::INFINITY);
                    if cost < *known - 1e-9 {
                        *known = cost;
                        open.push(Open { least: cost + rest, cost, node: nodes.len() as u32 });
                        nodes.push(next);
                    }
                }
            }
        }
        self.guide = guide;
        None
    }

    fn way(nodes: &[Node], last: u32) -> Vec<Node> {
        let mut way = vec![nodes[last as usize]];
        while way[way.len() - 1].before != u32::MAX {
            way.push(nodes[way[way.len() - 1].before as usize]);
        }
        way.reverse();
        way
    }

    /// Next time, look somewhere else.
    fn remember(&mut self, nodes: &[Node], last: u32) {
        for n in Search::way(nodes, last) {
            let (column, row) = (self.place(n.at) % self.columns, self.place(n.at) / self.columns);
            for y in row.saturating_sub(2)..(row + 3).min(self.rows) {
                for x in column.saturating_sub(2)..(column + 3).min(self.columns) {
                    let extra = &mut self.used[y * self.columns + x];
                    *extra = (*extra + 0.15).min(1.0);
                }
            }
        }
    }

    /// Joins pieces that turn to the same side into curves. Each touches the lines before and after it, so the way stays what it is.
    fn curves(&self, nodes: &[Node], last: u32) -> Vec<Curve> {
        let design = &self.task.design;
        let way = Search::way(nodes, last);
        let mut curves = Vec::new();
        let mut i = 1;
        while i < way.len() {
            let side = way[i].bend.signum();
            let first = i;
            // One straight piece between two curves to the same side is too short for their spirals, so they become one.
            while i < way.len() && way[i].bend.signum() == side {
                i += 1;
            }
            if side == 0 {
                continue;
            }
            let (a, b) = (way[first - 1], way[i - 1]);
            let turned = (b.angle - a.angle).abs();
            let pieces = way[first..i].iter().filter(|n| n.radius != 0.0).count();
            if turned < 0.02 {
                continue;
            }
            // Spirals turn too: a curve that turns little has to be a wide one to have room for them.
            let radius = (pieces as f64 * PIECE / turned).max(1.02 * design.radius).max(1.05 * design.spiral / turned);
            let curve = Curve { centre: a.at, radius, left: side > 0, spiral: design.spiral };
            let away = f64::from(side) * (radius + curve.shift());
            // The centre is so far from both lines. If they are nearly parallel, that leaves it open where along them: then in the middle.
            let (m, n) = (Point::direction(a.angle).left(), Point::direction(b.angle).left());
            let middle = (a.at + m * away + b.at + n * away) * 0.5;
            let (e, f) = (away - m.dot(middle - a.at), away - n.dot(middle - b.at));
            let loose = 0.02;
            let (xx, xy, yy) = (m.x * m.x + n.x * n.x + loose, m.x * m.y + n.x * n.y, m.y * m.y + n.y * n.y + loose);
            let (x, y) = (m.x * e + n.x * f, m.y * e + n.y * f);
            let det = xx * yy - xy * xy;
            let centre = middle + Point { x: (x * yy - y * xy) / det, y: (y * xx - x * xy) / det };
            curves.push(Curve { centre, ..curve });
        }
        curves
    }
}

/// Moves the centres a little until all curves fit together, and leaves out those that stay too short for their spirals.
pub fn fit(task: &Task, mut curves: Vec<Curve>) -> Option<Vec<Curve>> {
    use crate::plan::Misfit::{NoTangent, ShortArc, ShortLine};
    for round in 0..600 {
        let error = match Plan::new(task.from, &curves, task.to) {
            Ok(plan) => {
                // A little more than nothing should be left everywhere.
                let Some(i) = plan.room.iter().position(|r| *r < 2.0) else { return Some(curves) };
                let short = 2.5 - plan.room[i];
                if i % 2 == 0 { ShortLine(i / 2, short) } else { ShortArc(i / 2, short) }
            }
            Err(e) => e,
        };
        match error {
            // Two curves are too close: make them smaller if they can be, and move them away from each other.
            NoTangent(i) | ShortLine(i, _) => {
                let by = if let ShortLine(_, short) = error { (0.5 * short).min(10.0) + 0.5 } else { 5.0 };
                let last = curves.len();
                let (a, b) = (if i == 0 { task.from } else { curves[i - 1].centre }, if i == last { task.to } else { curves[i].centre });
                let way = (b - a) * (1.0 / (b - a).length().max(1e-6));
                for (which, sign) in [(i.wrapping_sub(1), -1.0), (i, 1.0)] {
                    if let Some(c) = curves.get_mut(which) {
                        c.radius = (c.radius - by).max(task.design.radius);
                        c.centre = c.centre + way * (0.5 * by * sign);
                    }
                }
            }
            // A curve turns too little for its spirals: first try a wider one.
            ShortArc(i, _) if round < 300 && curves[i].radius < 40.0 * task.design.radius => {
                // It stays where the road passes: the centre moves away from the middle of the arc.
                let (a, b) = (if i == 0 { task.from } else { curves[i - 1].centre }, curves.get(i + 1).map_or(task.to, |c| c.centre));
                let c = &mut curves[i];
                let wider = 1.1 * c.radius;
                let along = b - a;
                let inward = along.left() * (if c.left { 1.0 } else { -1.0 } / along.length().max(1e-6));
                c.centre = c.centre + inward * (wider - c.radius);
                c.radius = wider;
            }
            ShortArc(i, _) => {
                curves.remove(i);
            }
        }
    }
    None
}

/// The widest that the road itself is, from its middle
pub fn half(task: &Task) -> f64 {
    let shape = &task.design.shape;
    shape.lane + shape.shoulder + task.design.wider(1.0 / task.design.radius)
}
