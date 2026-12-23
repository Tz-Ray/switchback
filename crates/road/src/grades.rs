//! A profile that can be built: straight grades, joined by parabolas.
//!
//! The best of all profiles, from `profile`, bends a little everywhere. Nobody can stake that out. This finds one with few grades that costs
//! hardly more. Its unknowns are the grades and, for each curve, where its tangents meet and how long it is. In these unknowns all the design
//! rules are linear. The heights are not, so they are replaced by their tangents again and again, each time around the best place found so
//! far (sequential convex programming), and each time the least cost is found exactly.

use crate::interior::{Interior, Rule, System, decompose, divide, dot};
use crate::profile::{Problem, ROUNDS};

/// Where two grades meet, and how long the parabola between them is; it begins half of that before and ends half of that behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub station: f64,
    pub length: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grades {
    pub start: f64,
    /// How long the road is
    pub length: f64,
    /// One more than there are vertices; uphill is positive.
    pub slopes: Vec<f64>,
    pub vertices: Vec<Vertex>,
}

impl Grades {
    pub fn height(&self, station: f64) -> f64 {
        let bends: f64 = self.vertices.iter().zip(self.slopes.windows(2)).map(|(v, s)| (s[1] - s[0]) * v.below(station).0).sum();
        self.start + self.slopes[0] * station + bends
    }

    /// How steep the road is
    pub fn slope(&self, station: f64) -> f64 {
        let part = |v: &Vertex| ((station - v.station) / v.length + 0.5).clamp(0.0, 1.0);
        self.slopes[0] + self.vertices.iter().zip(self.slopes.windows(2)).map(|(v, s)| (s[1] - s[0]) * part(v)).sum::<f64>()
    }

    /// Heights of places that are equally far apart
    pub fn heights(&self, count: usize) -> Vec<f64> {
        (0..count).map(|i| self.height(self.length * i as f64 / (count - 1) as f64)).collect()
    }
}

impl Vertex {
    /// How much higher the road is at a station if the grade grows by 1 here, and how that changes with the place and the length
    fn below(&self, station: f64) -> (f64, f64, f64) {
        let into = station - self.station + 0.5 * self.length;
        if into <= 0.0 {
            (0.0, 0.0, 0.0)
        } else if into < self.length {
            let part = into / self.length;
            (0.5 * into * part, -part, 0.5 * part * (1.0 - part))
        } else {
            (station - self.station, -1.0, 0.0)
        }
    }
}

/// What a curve in the profile must obey
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// The steepest grade
    pub grade: f64,
    /// How much the grade may change in a metre, on a crest and in a sag
    pub crest: f64,
    pub sag: f64,
    /// The shortest curve
    pub shortest: f64,
    /// So much money a curve has to save, or it is left out.
    pub worth: f64,
}

/// First come all unknowns of the profile, then the earth prices of all stations. `slopes`: how the height of each station depends on the
/// former
struct Tangent {
    count: usize,
    slopes: Vec<Vec<f64>>,
    /// Whether the last height stays
    earth: Tridiagonal,
    /// How the earth prices follow the unknowns, for each station
    follows: Vec<Vec<f64>>,
    matrix: Vec<Vec<f64>>,
    couples: Vec<f64>,
    /// What moves the last height, and that divided by the matrix
    end: Vec<f64>,
    turned: Vec<f64>,
}

#[derive(Default)]
struct Tridiagonal {
    pivots: Vec<f64>,
    factors: Vec<f64>,
}

impl Tridiagonal {
    fn new(mut diagonal: Vec<f64>, beside: &[f64]) -> Tridiagonal {
        let mut factors = Vec::with_capacity(beside.len());
        for (i, b) in beside.iter().enumerate() {
            factors.push(b / diagonal[i]);
            diagonal[i + 1] -= b * factors[i];
        }
        Tridiagonal { pivots: diagonal, factors }
    }

    /// Many right sides at once: `rows[i]` has the values of all of them at station `i`.
    fn solve(&self, rows: &mut [Vec<f64>]) {
        let less = |from: &[f64], factor: f64, to: &mut [f64]| to.iter_mut().zip(from).for_each(|(t, f)| *t -= factor * f);
        for i in 1..rows.len() {
            let (before, from) = rows.split_at_mut(i);
            less(&before[i - 1], self.factors[i - 1], &mut from[0]);
        }
        for i in (0..rows.len()).rev() {
            rows[i].iter_mut().for_each(|r| *r /= self.pivots[i]);
            if i + 1 < rows.len() {
                let (before, from) = rows.split_at_mut(i + 1);
                less(&from[0], self.factors[i], &mut before[i]);
            }
        }
    }
}

impl System for Tangent {
    fn prepare(&mut self, stations: &[(f64, f64, f64)], rules: &[Rule], stiff: &[f64]) {
        let (n, m) = (stations.len(), self.count);
        let mut own: Vec<f64> = stations.iter().map(|s| s.2).collect();
        let mut beside = vec![0.0; n - 1];
        self.matrix = vec![vec![0.0; m]; m];
        for (rule, stiff) in rules.iter().zip(stiff) {
            if rule.of_heights {
                let mut row = vec![0.0; m];
                rule.terms().for_each(|(i, f)| row.iter_mut().zip(&self.slopes[i]).for_each(|(r, s)| *r += f * s));
                for i in 0..m {
                    let factor = row[i] * stiff;
                    self.matrix[i][..=i].iter_mut().zip(&row).for_each(|(sum, r)| *sum += factor * r);
                }
                continue;
            }
            for (i, a) in rule.terms() {
                for (j, b) in rule.terms().filter(|(j, _)| *j <= i) {
                    let value = a * b * stiff;
                    match (i.checked_sub(m), j.checked_sub(m)) {
                        (Some(i), Some(j)) if i == j => own[i] += value,
                        (Some(_), Some(j)) => beside[j] += value,
                        _ => self.matrix[i][j] += value,
                    }
                }
            }
        }
        self.earth = Tridiagonal::new(own, &beside);
        self.couples = stations.iter().map(|s| s.1).collect();
        self.follows = self.slopes.iter().zip(&self.couples).map(|(row, c)| row.iter().map(|s| s * c).collect()).collect();
        self.earth.solve(&mut self.follows);
        for ((row, follows), (zz, ze, _)) in self.slopes.iter().zip(&self.follows).zip(stations) {
            // What the height of this station does to the unknowns, if the earth prices follow
            for i in 0..m {
                let factor = row[i];
                if factor != 0.0 {
                    for ((sum, s), f) in self.matrix[i][..=i].iter_mut().zip(row).zip(follows) {
                        *sum += factor * (zz * s - ze * f);
                    }
                }
            }
        }
        decompose(&mut self.matrix);
        self.turned = self.end.clone();
        divide(&self.matrix, &mut self.turned);
    }

    fn solve(&self, stations: &[(f64, f64)], mut unknowns: Vec<f64>) -> Vec<f64> {
        let m = self.count;
        let mut earth: Vec<Vec<f64>> = stations.iter().zip(&unknowns[m..]).map(|(s, u)| vec![s.1 + u]).collect();
        self.earth.solve(&mut earth);
        let mut right = unknowns[..m].to_vec();
        for (i, row) in self.slopes.iter().enumerate() {
            let force = stations[i].0 - self.couples[i] * earth[i][0];
            right.iter_mut().zip(row).for_each(|(r, s)| *r += force * s);
        }
        divide(&self.matrix, &mut right);
        // The last height does not move.
        let force = dot(&self.end, &right) / dot(&self.end, &self.turned);
        right.iter_mut().zip(&self.turned).for_each(|(r, t)| *r -= force * t);
        for (i, e) in earth.iter().enumerate() {
            unknowns[m + i] = e[0] - dot(&self.follows[i], &right);
        }
        unknowns[..m].copy_from_slice(&right);
        unknowns
    }

    fn station(&self, i: usize, unknowns: &[f64]) -> (f64, f64) {
        (dot(&self.slopes[i], unknowns), unknowns[self.count + i])
    }
}

/// A profile and what it costs, with the fine for what it breaks
#[derive(Clone, Debug)]
struct Found {
    grades: Grades,
    cost: f64,
    fine: f64,
}

impl Found {
    fn total(&self) -> f64 {
        self.cost + self.fine
    }
}

struct Search<'a> {
    problem: &'a Problem<'a>,
    rules: Rules,
    fine: f64,
}

impl Search<'_> {
    fn judge(&self, grades: Grades) -> Found {
        let r = &self.rules;
        let cost = self.problem.cost(&grades.heights(self.problem.sections.len()));
        let steep: f64 = grades.slopes.iter().map(|s| (s.abs() - r.grade).max(0.0)).sum();
        let sharp: f64 = grades.vertices.iter().zip(grades.slopes.windows(2)).map(|(v, s)| sharp(r, v, s[1] - s[0])).sum();
        let miss = grades.height(grades.length) - self.problem.end;
        // Legs that lie too high above each other
        let heights = grades.heights(self.problem.sections.len());
        let over: f64 = self.problem.pairs.iter().map(|p| (p.apart(&heights) - p.limit).max(0.0)).sum::<f64>() + outside(self.problem, &heights);
        Found { grades, cost, fine: self.fine * (steep + sharp + (miss.abs() + over) / 100.0) }
    }

    /// The best nearby. `reach`: how far curves may move and by how much they may become longer or shorter, in metres. With 0 only the grades
    /// change, and then the heights depend on the unknowns without any error, so it is the best of all.
    /// `exact`: how much money for each metre of road does not matter
    fn near(&self, from: &Grades, reach: f64, exact: f64) -> Option<Grades> {
        let (p, r) = (self.problem, &self.rules);
        let (n, m, step) = (p.sections.len(), from.vertices.len(), p.step);
        let moving = reach > 0.0;
        // The unknowns are changes: of the grades, then of the places and lengths.
        let count = if moving { 3 * m + 1 } else { m + 1 };
        let (place, length) = (|j: usize| m + 1 + j, |j: usize| 2 * m + 1 + j);
        let row = |station: f64| {
            let mut row = vec![0.0; count];
            row[0] = station;
            for (j, v) in from.vertices.iter().enumerate() {
                let (more, by_place, by_length) = v.below(station);
                row[j] -= more;
                row[j + 1] += more;
                if moving {
                    let bend = from.slopes[j + 1] - from.slopes[j];
                    row[place(j)] = bend * by_place;
                    row[length(j)] = bend * by_length;
                }
            }
            row
        };
        let slopes: Vec<Vec<f64>> = (0..n).map(|i| row(from.length * i as f64 / (n - 1) as f64)).collect();
        let mut rules = Vec::new();
        for (j, s) in from.slopes.iter().enumerate() {
            rules.push(Rule::new(&[(j, 1.0)], r.grade - s).or_pay(self.fine));
            rules.push(Rule::new(&[(j, -1.0)], r.grade + s).or_pay(self.fine));
            if moving {
                rules.push(Rule::new(&[(j, 1.0)], 1e-3 * reach));
                rules.push(Rule::new(&[(j, -1.0)], 1e-3 * reach));
            }
        }
        for (j, v) in from.vertices.iter().enumerate() {
            let bend = from.slopes[j + 1] - from.slopes[j];
            for (sign, rate) in [(1.0, r.sag), (-1.0, r.crest)] {
                let terms = [(j + 1, sign), (j, -sign), (if moving { length(j) } else { 0 }, -rate)];
                rules.push(Rule::new(&terms[..if moving { 3 } else { 2 }], rate * v.length - sign * bend).or_pay(self.fine));
            }
            if !moving {
                continue;
            }
            rules.push(Rule::new(&[(length(j), -1.0)], v.length - r.shortest));
            for sign in [1.0, -1.0] {
                rules.push(Rule::new(&[(place(j), sign)], reach));
                rules.push(Rule::new(&[(length(j), sign)], reach));
            }
            // Curves do not overlap, and they stay within the road.
            let begins = v.station - 0.5 * v.length;
            if j == 0 {
                rules.push(Rule::new(&[(place(j), -1.0), (length(j), 0.5)], begins));
            } else {
                let before = &from.vertices[j - 1];
                let room = begins - before.station - 0.5 * before.length;
                rules.push(Rule::new(&[(place(j), -1.0), (length(j), 0.5), (place(j - 1), 1.0), (length(j - 1), 0.5)], room));
            }
            if j + 1 == m {
                rules.push(Rule::new(&[(place(j), 1.0), (length(j), 0.5)], from.length - v.station - 0.5 * v.length));
            }
        }
        for pair in p.pairs {
            for sign in [1.0, -1.0] {
                rules.push(Rule::of_heights(&pair.terms(sign), pair.limit).or_pay(self.fine / 100.0));
            }
        }
        for (i, l) in p.limits.iter().enumerate().take(n - 1).skip(1) {
            rules.extend(l.heights().map(|(sign, limit)| Rule::of_heights(&[(i, sign)], limit).or_pay(self.fine / 100.0)));
        }
        rules.extend(p.prices.rules(n, step, |i| count + i));
        let base = from.heights(n);
        // Begins with a small error in the last height, which the first full step takes away.
        let mut at = vec![0.0; count + n];
        let error = p.end - base[n - 1];
        at[..=m].iter_mut().for_each(|a| *a = error / from.length);
        let (low, high) = p.prices.worth();
        at[count..].iter_mut().for_each(|e| *e = 0.5 * (low + high));
        let end = slopes[n - 1].clone();
        let system = Tangent {
            count,
            slopes,
            earth: Tridiagonal::default(),
            follows: Vec::new(),
            matrix: Vec::new(),
            couples: Vec::new(),
            end,
            turned: Vec::new(),
        };
        let shares = (0..n).map(|i| p.share(i)).collect();
        let mut inside = Interior::new(system, at, rules, base, p.sections, shares, p.prices);
        let mut last = f64::INFINITY;
        for _ in 0..ROUNDS {
            if !inside.round() {
                return None;
            }
            let gap = inside.gap();
            if inside.excess() < 1e-9 && (gap < exact * from.length || gap > 0.9 * last && gap < 0.1 * from.length) {
                break;
            }
            last = gap;
        }
        let mut grades = from.clone();
        for (s, a) in grades.slopes.iter_mut().zip(&inside.at) {
            *s += a;
        }
        if moving {
            for (j, v) in grades.vertices.iter_mut().enumerate() {
                v.station += inside.at[place(j)];
                v.length += inside.at[length(j)];
            }
            // Heights are not quite linear, so the end is missed a little.
            let miss = p.end - grades.height(grades.length);
            grades.slopes.iter_mut().for_each(|s| *s += miss / from.length);
        }
        Some(grades)
    }

    /// Goes on until it does not get cheaper.
    fn improve(&self, mut best: Found, steps: usize) -> Found {
        let mut reach = 30.0;
        for _ in 0..steps {
            // After a move, the grades that fit it best are found without any error.
            if let Some(next) = self.near(&best.grades, reach, 0.01).and_then(|g| self.settle(&g))
                && next.total() < best.total()
            {
                let gained = best.total() - next.total();
                best = next;
                reach *= 1.5;
                if gained < 1e-5 * best.total() {
                    break;
                }
            } else {
                reach *= 0.3;
                if reach < 0.1 {
                    break;
                }
            }
        }
        best
    }

    /// The same profile with one curve more, for each place where there is room. A parabola consists of two that are half as long, and on a
    /// straight grade there may be a curve that does not bend.
    fn with_one_more(&self, grades: &Grades) -> Vec<Grades> {
        let shortest = self.rules.shortest;
        let mut all = Vec::new();
        for (j, v) in grades.vertices.iter().enumerate().filter(|(_, v)| v.length >= 2.0 * shortest) {
            let mut more = grades.clone();
            let half = |side: f64| Vertex { station: v.station + 0.25 * side * v.length, length: 0.5 * v.length };
            more.vertices.splice(j..=j, [half(-1.0), half(1.0)]);
            more.slopes.insert(j + 1, 0.5 * (grades.slopes[j] + grades.slopes[j + 1]));
            all.push(more);
        }
        let begins = grades.vertices.iter().map(|v| v.station - 0.5 * v.length).chain([grades.length]);
        let ends = [0.0].into_iter().chain(grades.vertices.iter().map(|v| v.station + 0.5 * v.length));
        for (j, (from, to)) in ends.zip(begins).enumerate() {
            // Two places on a long grade, one on a short one
            let places: &[f64] = if to - from >= 3.0 * shortest { &[0.3, 0.7] } else { &[0.5] };
            for part in places.iter().filter(|_| to - from >= shortest) {
                let mut more = grades.clone();
                more.vertices.insert(j, Vertex { station: from + part * (to - from), length: shortest });
                more.slopes.insert(j, grades.slopes[j]);
                all.push(more);
            }
        }
        all
    }

    fn with_one_less(&self, grades: &Grades) -> Vec<Grades> {
        let corner = |g: &Grades, j: usize| if j == 0 { 0.0 } else { g.vertices.get(j - 1).map_or(g.length, |v| v.station) };
        let without = |j: usize| {
            let mut less = grades.clone();
            less.vertices.remove(j);
            let (from, gone, to) = (corner(grades, j), corner(grades, j + 1), corner(grades, j + 2));
            less.slopes[j] = ((gone - from) * grades.slopes[j] + (to - gone) * grades.slopes[j + 1]) / (to - from);
            less.slopes.remove(j + 1);
            less
        };
        (0..grades.vertices.len()).map(without).collect()
    }

    /// Only the grades change, to the best that these curves allow.
    fn settle(&self, grades: &Grades) -> Option<Found> {
        self.near(grades, 0.0, 0.01).map(|g| self.judge(g))
    }
}

/// By how much stations are too low or too high, in all
fn outside(problem: &Problem, heights: &[f64]) -> f64 {
    let inner = 1..heights.len() - 1;
    let over = |i: usize| problem.limits[i].heights().map(|(sign, limit)| (sign * heights[i] - limit).max(0.0)).sum::<f64>();
    inner.map(over).sum()
}

fn sharp(r: &Rules, v: &Vertex, bend: f64) -> f64 {
    (bend - r.sag * v.length).max(-bend - r.crest * v.length).max(0.0)
}

/// Curves for a profile that bends everywhere. Each stretch that bends in one direction becomes one parabola with the same bend, the same
/// centre and the same spread, and so the heights before and after it stay the same.
fn first(problem: &Problem, rules: &Rules, ideal: &[f64]) -> Grades {
    let (n, step) = (ideal.len(), problem.step);
    let length = step * (n - 1) as f64;
    let around = (0.75 * rules.shortest / step).ceil() as usize;
    let mean = |i: usize| {
        let near = around.min(i).min(n - 1 - i);
        ideal[i - near..=i + near].iter().sum::<f64>() / (2 * near + 1) as f64
    };
    let smooth: Vec<f64> = (0..n).map(mean).collect();
    let bends: Vec<f64> = (0..n).map(|i| if i == 0 || i == n - 1 { 0.0 } else { (smooth[i + 1] - 2.0 * smooth[i] + smooth[i - 1]) / step }).collect();
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut corners = vec![(0.0, problem.start)];
    let mut from = 1;
    while from < n - 1 {
        let mut to = from + 1;
        while to < n - 1 && bends[to] * bends[from] > 0.0 {
            to += 1;
        }
        let sum = |f: &dyn Fn(f64) -> f64| (from..to).map(|i| bends[i] * f(i as f64 * step)).sum::<f64>();
        let bend = sum(&|_| 1.0);
        let free = vertices.last().map_or(0.0, |v| v.station + 0.5 * v.length);
        // What hardly bends is left to its neighbours.
        if bend.abs() > 0.002 {
            let centre = sum(&|s| s) / bend;
            let spread = (12.0 * sum(&|s| (s - centre) * (s - centre)) / bend).max(0.0).sqrt();
            let long = spread.min(2.0 * (centre - free)).min(2.0 * (length - centre)).max(rules.shortest);
            let station = centre.max(free + 0.5 * long);
            if station + 0.5 * long <= length {
                vertices.push(Vertex { station, length: long });
                corners.push((station, smooth[((station / step).round() as usize).min(n - 1)]));
            }
        }
        from = to;
    }
    corners.push((length, problem.end));
    let slopes = corners.windows(2).map(|c| (c[1].1 - c[0].1) / (c[1].0 - c[0].0)).collect();
    Grades { start: problem.start, length, slopes, vertices }
}

/// Finds a profile of grades and parabolas that is close to `ideal`. `fine`: what it costs to break a grade by 1. If no such profile obeys all
/// rules, this is one that breaks them as little as is worth it. `None` only if the numbers fail.
pub fn build(problem: &Problem, rules: Rules, ideal: &[f64], fine: f64) -> Option<Grades> {
    let search = Search { problem, rules, fine };
    let mut best = search.improve(search.settle(&first(problem, &rules, ideal))?, 20);
    // Adds one curve after the other as long as each saves enough, and then leaves out those that no longer do.
    for (more, worth) in [(true, -rules.worth), (false, rules.worth)] {
        loop {
            let others = if more { search.with_one_more(&best.grades) } else { search.with_one_less(&best.grades) };
            let mut found: Vec<Found> = others.iter().filter_map(|g| search.settle(g)).collect();
            found.sort_by(|a, b| a.total().total_cmp(&b.total()));
            let better = found.into_iter().take(2).map(|f| search.improve(f, 6)).min_by(|a, b| a.total().total_cmp(&b.total()));
            match better {
                Some(next) if next.total() < best.total() + worth => best = next,
                _ => break,
            }
        }
    }
    polish(problem, rules, &best.grades, fine)
}

/// Moves the curves of a profile to where they are best, and then finds the grades that obey all rules exactly, if there are any. The problem may
/// have other stations than the one that the profile was made for.
pub fn polish(problem: &Problem, rules: Rules, grades: &Grades, fine: f64) -> Option<Grades> {
    let search = Search { problem, rules, fine };
    let best = search.improve(search.settle(grades)?, 40).grades;
    let obeys = |g: &Grades| {
        let heights = g.heights(problem.sections.len());
        g.slopes.iter().all(|s| s.abs() <= rules.grade + 1e-9)
            && g.vertices.iter().zip(g.slopes.windows(2)).all(|(v, s)| sharp(&rules, v, s[1] - s[0]) <= 1e-9)
            && (g.height(g.length) - problem.end).abs() < 1e-6
            && problem.pairs.iter().all(|p| p.apart(&heights) <= p.limit + 1e-6)
            && outside(problem, &heights) < 1e-6
    };
    let exact = Search { fine: f64::INFINITY, ..search }.near(&best, 0.0, 1e-4).filter(obeys);
    Some(exact.unwrap_or(best))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Limits, Pair, Prices};
    use crate::section::Section;
    use crate::section::tests::level;

    const PRICES: Prices = Prices { cut: 6.0, fill: 4.0, borrow: 7.0, waste: 2.0, haul: 0.004, yields: 0.9 };
    const RULES: Rules = Rules { grade: 0.08, crest: 0.002, sag: 0.001, shortest: 55.0, worth: 1500.0 };

    #[test]
    fn a_parabola_joins_its_tangents() {
        let vertices = vec![Vertex { station: 200.0, length: 100.0 }, Vertex { station: 400.0, length: 80.0 }];
        let g = Grades { start: 10.0, length: 600.0, slopes: vec![0.05, -0.03, 0.02], vertices };
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
        near(g.height(150.0), 17.5);
        near(g.height(200.0), 20.0 - 0.08 * 100.0 / 8.0);
        near(g.height(250.0), 18.5);
        near(g.height(600.0), 20.0 - 6.0 + 4.0);
        for station in [0.0, 170.0, 220.0, 300.0, 390.0, 500.0] {
            assert!((g.slope(station) - (g.height(station + 1e-4) - g.height(station - 1e-4)) / 2e-4).abs() < 1e-7);
        }
        // How heights change with places and lengths
        for station in [160.0, 230.0, 390.0] {
            for v in &g.vertices {
                let moved = |by: f64, longer: f64| Vertex { station: v.station + by, length: v.length + longer }.below(station).0;
                assert!((v.below(station).1 - (moved(1e-4, 0.0) - moved(-1e-4, 0.0)) / 2e-4).abs() < 1e-6);
                assert!((v.below(station).2 - (moved(0.0, 1e-4) - moved(0.0, -1e-4)) / 2e-4).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn legs_above_each_other_keep_their_distance() {
        let (n, step) = (121, 15.0);
        let ground = |s: f64| 300.0 + 12.0 * (s * 0.005).sin() + 4.0 * (s * 0.017).sin();
        let sections: Vec<Section> = (0..n).map(|i| level(ground(i as f64 * step))).collect();
        let limits = vec![
            Limits {
                rise: RULES.grade,
                fall: RULES.grade,
                crest: RULES.crest,
                sag: RULES.sag,
                lowest: f64::NEG_INFINITY,
                highest: f64::INFINITY
            };
            n
        ];
        let length = step * (n - 1) as f64;
        let pairs: Vec<Pair> = (10..40).map(|a| Pair { a, b: 110 - a, part: 0.5, limit: 6.0 }).collect();
        let problem = Problem { step, sections: &sections, limits: &limits, prices: PRICES, start: ground(0.0), end: ground(length), pairs: &pairs };
        let alone = Problem { pairs: &[], ..problem }.solve(1e-6).unwrap();
        assert!(pairs.iter().any(|p| p.apart(&alone.heights) > 9.0));
        let ideal = problem.solve(1e-6).unwrap();
        let grades = build(&problem, RULES, &ideal.heights, 1e9).unwrap();
        let heights = grades.heights(n);
        assert!(pairs.iter().all(|p| p.apart(&heights) <= 6.0 + 1e-6));
        let cost = problem.cost(&heights);
        println!("{} curves with legs, {cost:.0} instead of at least {:.0}, alone {:.0}", grades.vertices.len(), ideal.bound, alone.cost);
        assert!(cost < 1.05 * ideal.bound);
    }

    #[test]
    fn it_can_be_built_and_costs_little_more_than_the_best() {
        let (n, step) = (201, 15.0);
        let ground = |s: f64| 300.0 + 0.03 * s + 14.0 * (s * 0.004).sin() + 5.0 * (s * 0.013).sin() + 1.5 * (s * 0.05).cos();
        let sections: Vec<Section> = (0..n).map(|i| level(ground(i as f64 * step))).collect();
        let limits = vec![
            Limits {
                rise: RULES.grade,
                fall: RULES.grade,
                crest: RULES.crest,
                sag: RULES.sag,
                lowest: f64::NEG_INFINITY,
                highest: f64::INFINITY
            };
            n
        ];
        let length = step * (n - 1) as f64;
        let problem = Problem { step, sections: &sections, limits: &limits, prices: PRICES, start: ground(0.0), end: ground(length), pairs: &[] };
        let ideal = problem.solve(1e-6).unwrap();
        let grades = build(&problem, RULES, &ideal.heights, 1e9).unwrap();
        let cost = problem.cost(&grades.heights(n));
        println!("{} curves, {cost:.0} instead of at least {:.0}", grades.vertices.len(), ideal.bound);
        assert!(cost > ideal.bound && cost < 1.05 * ideal.bound, "{cost} {}", ideal.bound);
        assert!(grades.vertices.len() < 20);
        for (i, v) in grades.vertices.iter().enumerate() {
            assert!(v.length >= RULES.shortest - 1e-6);
            let end = grades.vertices.get(i + 1).map_or(length, |w| w.station - 0.5 * w.length);
            assert!(v.station + 0.5 * v.length <= end + 1e-6);
        }
    }
}
