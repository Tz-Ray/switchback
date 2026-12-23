//! An interior-point method for roads: finds the best heights and earth prices together.
//!
//! The cost of a road is the greatest value that the earth prices can give it, so what is wanted is the least over all heights of the greatest
//! over all prices. How the heights come from the unknowns is left to a [`System`]: for the best of all profiles each height is an unknown,
//! for one that can be built the unknowns are its grades and curves.

use crate::profile::Prices;
use crate::section::{Layer, Section};

/// An inequality `sum of factor * unknown <= limit` with its slack and its price
pub struct Rule {
    terms: [(usize, f64); 4],
    count: usize,
    /// Whether it is about the heights of stations and not about the unknowns themselves
    pub of_heights: bool,
    pub limit: f64,
    /// 1 if it is about unknowns that are to make the cost small, and -1 for prices, which are to make it large
    sign: f64,
    slack: f64,
    pub price: f64,
    /// By how much it is exceeded, if that is allowed for `fine`, and what is missing until the price is as high as the fine
    over: f64,
    fine: f64,
    left: f64,
}

impl Rule {
    pub fn new(terms: &[(usize, f64)], limit: f64) -> Rule {
        let mut all = [(0, 0.0); 4];
        all[..terms.len()].copy_from_slice(terms);
        let (fine, left) = (f64::INFINITY, f64::INFINITY);
        Rule { terms: all, count: terms.len(), of_heights: false, limit, sign: 1.0, slack: 1.0, price: 1.0, over: 0.0, fine, left }
    }

    /// The same for prices
    pub fn of_prices(terms: &[(usize, f64)], limit: f64) -> Rule {
        Rule { sign: -1.0, ..Rule::new(terms, limit) }
    }

    /// The same for heights: each term has the number of a station.
    pub fn of_heights(terms: &[(usize, f64)], limit: f64) -> Rule {
        Rule { of_heights: true, ..Rule::new(terms, limit) }
    }

    /// The same, but it may be exceeded for so much money
    pub fn or_pay(self, fine: f64) -> Rule {
        Rule { fine, ..self }
    }

    pub fn terms(&self) -> impl Iterator<Item = (usize, f64)> + use<> {
        let terms = self.terms;
        (0..self.count).map(move |i| terms[i])
    }

    /// By how much it is exceeded, and what must be paid for that. `sum`: that of the terms
    fn fined(&self, sum: f64) -> (f64, f64) {
        let over = if self.fine.is_finite() { (sum - self.limit).max(0.0) } else { 0.0 };
        (over, if over > 0.0 { over * self.fine } else { 0.0 })
    }

    /// How far the slack, the price and the excess are from what they should be, all in the unit of the limit, and how quickly the price
    /// has to follow. `aims`: what slack times price should become, and excess times what is left of the fine
    fn off(&self, sum: f64, aims: [f64; 2]) -> (f64, f64) {
        let mut off = sum - self.limit + aims[0] / self.price;
        let mut gives = self.slack / self.price;
        if self.fine.is_finite() {
            off -= aims[1] / self.left;
            gives += self.over / self.left;
        }
        (off, 1.0 / gives)
    }

    /// How slack, price and excess change if the sum does
    fn follow(&self, sum: f64, change: f64, aims: [f64; 2]) -> [f64; 3] {
        let (off, stiff) = self.off(sum, aims);
        let price = stiff * (change + off);
        let slack = (aims[0] - self.slack * price) / self.price - self.slack;
        let over = if self.fine.is_finite() { (aims[1] + self.over * price) / self.left - self.over } else { 0.0 };
        [slack, price, over]
    }

    /// Slack times price, and excess times what is left of the fine
    fn product(&self) -> f64 {
        self.slack * self.price + if self.fine.is_finite() { self.over * self.left } else { 0.0 }
    }

    /// The numbers that must stay above 0, each with its change
    fn positive(&self, [slack, price, over]: [f64; 3]) -> [(f64, f64); 4] {
        [(self.slack, slack), (self.price, price), (self.over, over), (self.left, -price)]
    }
}

/// The height of a road at one station as a stack of layers, each of which is somewhere between empty and full. In a layer the widths of cut
/// and fill change evenly. Together, over all heights, they do not, and a method that relies on smooth functions would jump back and forth.
struct Stack {
    lowest: f64,
    /// Cut and fill if all layers are empty
    areas: (f64, f64),
    layers: Vec<Filled>,
    /// What a metre more of height costs
    price: f64,
    /// What this station needs, for as much road as it stands for
    need: f64,
    /// All that is filled
    full: f64,
    /// Sums over all layers of 1, need, and need squared, each times what the layer gives
    sums: (f64, f64, f64),
}

struct Filled {
    layer: Layer,
    /// How much of the layer is filled, and the price for being empty
    full: f64,
    empty_price: f64,
    /// What is left of it, and the price for being full
    left: f64,
    full_price: f64,
    /// What a metre more costs in this layer, how much more earth it needs, and how much the layer gives if the price rises by 1
    cost: f64,
    need: f64,
    gives: f64,
}

/// How a layer changes: its filling and the prices for being empty and full
#[derive(Clone, Copy, Default)]
struct Move {
    more: f64,
    empty: f64,
    full: f64,
}

/// How everything changes in one round. The layers of all stacks are in one list.
struct Step {
    unknowns: Vec<f64>,
    rules: Vec<[f64; 3]>,
    prices: Vec<f64>,
    layers: Vec<Move>,
    length: f64,
}

impl Filled {
    /// By how much a layer wants to be fuller, at a price for height
    fn wants(&self, price: f64, aim: f64, before: Move) -> f64 {
        let (empty, full) = (aim - before.more * before.empty, aim + before.more * before.full);
        price - self.cost + empty / self.full - full / self.left
    }

    fn positive(&self, m: &Move) -> [(f64, f64); 4] {
        [(self.full, m.more), (self.empty_price, m.empty), (self.left, -m.more), (self.full_price, m.full)]
    }
}

impl Stack {
    fn new(section: &Section, z: f64, centre: f64) -> Stack {
        let mut low = section.lowest();
        let fill = |layer: Layer| {
            let part = 0.05 * layer.thickness;
            let full = (z - low).clamp(part, layer.thickness - part);
            low += layer.thickness;
            let left = layer.thickness - full;
            Filled { layer, full, left, empty_price: centre / full, full_price: centre / left, cost: 0.0, need: 0.0, gives: 0.0 }
        };
        let layers = section.layers().map(fill).collect();
        let lowest = section.lowest();
        let areas = (section.cut(lowest).value, section.fill(lowest).value);
        Stack { lowest, areas, layers, price: 0.0, need: 0.0, full: 0.0, sums: (0.0, 0.0, 0.0) }
    }

    /// Finds costs, needs and how soft the layers are, for an earth price. `share`: how many metres of road the station stands for
    fn look(&mut self, p: &Prices, share: f64, earth: f64) {
        let (for_cut, for_fill) = (share * (p.cut - earth * p.yields), share * (p.fill + earth));
        let (mut one, mut two, mut three) = (0.0, 0.0, 0.0);
        self.need = share * (self.areas.1 - p.yields * self.areas.0);
        self.full = 0.0;
        for f in &mut self.layers {
            let ((cut, cuts), (fill, fills)) = (f.layer.cut, f.layer.fill);
            let (cut_here, fill_here) = (cut + cuts * f.full, fill + fills * f.full);
            f.cost = for_cut * cut_here + for_fill * fill_here;
            f.need = share * (fill_here - p.yields * cut_here);
            f.gives = 1.0 / ((for_cut * cuts + for_fill * fills).max(0.0) + f.empty_price / f.full + f.full_price / f.left);
            self.need += share * f.full * (fill + 0.5 * fills * f.full - p.yields * (cut + 0.5 * cuts * f.full));
            self.full += f.full;
            one += f.gives;
            two += f.need * f.gives;
            three += f.need * f.need * f.gives;
        }
        self.sums = (one, two, three);
    }

    /// What the layers add to the matrix for the height and the earth price of the station, once they themselves are eliminated
    fn stiffness(&self) -> (f64, f64, f64) {
        let (one, need, square) = self.sums;
        (1.0 / one, need / one, need * need / one - square)
    }

    /// What the layers want together, and how much earth that needs
    fn wants(&self, aim: f64, before: &[Move]) -> (f64, f64) {
        self.layers.iter().zip(before).fold((0.0, 0.0), |(wants, needs), (f, b)| {
            let more = f.wants(self.price, aim, *b) * f.gives;
            (wants + more, needs + f.need * more)
        })
    }

    /// How much is missing in the layers for the height to be `z`
    fn missing(&self, z: f64) -> f64 {
        z - self.lowest - self.full
    }

    /// What the layers add to the right side for the height and for the earth price
    fn push(&self, z: f64, (wants, needs): (f64, f64)) -> (f64, f64) {
        let price = (self.missing(z) - wants) / self.sums.0;
        (self.price + price, self.need + needs + self.sums.1 * price)
    }

    /// How the layers change if the height and the earth price do. Gives the change of the price.
    fn follow(&self, z: f64, (height, earth): (f64, f64), wants: f64, aim: f64, before: &[Move], moves: &mut Vec<Move>) -> f64 {
        let price = (height + self.missing(z) + self.sums.1 * earth - wants) / self.sums.0;
        for (f, b) in self.layers.iter().zip(before) {
            let more = (price - f.need * earth + f.wants(self.price, aim, *b)) * f.gives;
            let (empty, full) = (aim - b.more * b.empty, aim + b.more * b.full);
            moves.push(Move {
                more,
                empty: (empty - f.empty_price * more) / f.full - f.empty_price,
                full: (full + f.full_price * more) / f.left - f.full_price,
            });
        }
        price
    }

    fn product(&self) -> f64 {
        self.layers.iter().map(|f| f.full * f.empty_price + f.left * f.full_price).sum()
    }

    fn go(&mut self, price: f64, moves: &[Move], length: f64) {
        self.price += length * price;
        for (f, m) in self.layers.iter_mut().zip(moves) {
            f.full += length * m.more;
            f.left -= length * m.more;
            f.empty_price += length * m.empty;
            f.full_price += length * m.full;
        }
    }
}

/// How heights and earth prices depend on the unknowns, and how to solve for them. All that depends is linear.
pub trait System {
    /// Prepares for solving. `stations`: how the forces on height and earth price of each station change with them, as in `Stack::stiffness`.
    /// `rules` come with how stiff they are.
    fn prepare(&mut self, stations: &[(f64, f64, f64)], rules: &[Rule], stiff: &[f64]);
    /// How much the unknowns have to change for these forces on height and earth price of each station, and on the unknowns themselves
    fn solve(&self, stations: &[(f64, f64)], unknowns: Vec<f64>) -> Vec<f64>;
    /// The part of the height and the earth price of a station that depends on the unknowns
    fn station(&self, i: usize, unknowns: &[f64]) -> (f64, f64);
}

pub struct Interior<S: System> {
    pub system: S,
    pub at: Vec<f64>,
    pub rules: Vec<Rule>,
    /// What is to be added to the heights
    base: Vec<f64>,
    /// How many metres of road each station stands for
    shares: Vec<f64>,
    prices: Prices,
    stacks: Vec<Stack>,
    /// Where the layers of each stack begin in a list of all
    begins: Vec<usize>,
    none: Vec<Move>,
    /// How many products of a slack and its price there are
    pairs: usize,
}

impl<S: System> Interior<S> {
    pub fn new(system: S, at: Vec<f64>, mut rules: Vec<Rule>, base: Vec<f64>, sections: &[Section], shares: Vec<f64>, prices: Prices) -> Self {
        let z = |i: usize| base[i] + system.station(i, &at).0;
        let typical = |(i, s): (usize, &Section)| shares[i] * (prices.cut * s.cut(z(i)).value + prices.fill * s.fill(z(i)).value);
        let centre = sections.iter().enumerate().map(typical).sum::<f64>() / sections.len() as f64 + 1.0;
        let heights: Vec<f64> = (0..base.len()).map(z).collect();
        for rule in &mut rules {
            let sum: f64 = rule.terms().map(|(i, f)| f * if rule.of_heights { heights[i] } else { at[i] }).sum();
            rule.slack = (rule.limit - sum).max(0.1 * rule.limit.abs()).max(1e-3);
            rule.price = centre / rule.slack;
            if rule.fine.is_finite() {
                rule.price = rule.price.min(0.5 * rule.fine);
                rule.left = rule.fine - rule.price;
                rule.over = centre / rule.left;
            }
        }
        let stacks: Vec<Stack> = sections.iter().enumerate().map(|(i, s)| Stack::new(s, z(i), centre)).collect();
        let mut begins = Vec::with_capacity(stacks.len());
        let mut layers = 0;
        for stack in &stacks {
            begins.push(layers);
            layers += stack.layers.len();
        }
        let pairs = rules.iter().map(|r| if r.fine.is_finite() { 2 } else { 1 }).sum::<usize>() + 2 * layers;
        Interior { system, at, rules, base, shares, prices, stacks, begins, none: vec![Move::default(); layers], pairs }
    }

    pub fn heights(&self) -> Vec<f64> {
        (0..self.base.len()).map(|i| self.base[i] + self.system.station(i, &self.at).0).collect()
    }

    /// The sum of the terms of each rule
    fn sums(&self) -> Vec<f64> {
        let heights = self.heights();
        self.rules.iter().map(|r| r.terms().map(|(i, f)| f * if r.of_heights { heights[i] } else { self.at[i] }).sum()).collect()
    }

    /// By how much rules with a fine are broken in all, and what that costs
    pub fn fined(&self) -> (f64, f64) {
        self.rules.iter().zip(self.sums()).map(|(r, s)| r.fined(s)).fold((0.0, 0.0), |sum, f| (sum.0 + f.0, sum.1 + f.1))
    }

    /// About how much dearer this is than the best
    pub fn gap(&self) -> f64 {
        self.rules.iter().map(Rule::product).sum::<f64>() + self.stacks.iter().map(Stack::product).sum::<f64>()
    }

    /// By how much a rule is broken without a fine
    pub fn excess(&self) -> f64 {
        self.rules.iter().zip(self.sums()).map(|(r, s)| s - r.limit - r.over).fold(0.0, f64::max)
    }

    /// One round. `false`: it cannot go on.
    pub fn round(&mut self) -> bool {
        let earth = |i: usize| self.system.station(i, &self.at).1;
        for (i, stack) in self.stacks.iter_mut().enumerate() {
            stack.look(&self.prices, self.shares[i], earth(i));
        }
        let stations: Vec<(f64, f64, f64)> = self.stacks.iter().map(Stack::stiffness).collect();
        let stiff: Vec<f64> = self.rules.iter().map(|r| r.sign * r.off(0.0, [0.0; 2]).1).collect();
        self.system.prepare(&stations, &self.rules, &stiff);
        // Mehrotra's rule: first try to go all the way. How well that works says how much one should keep to the middle, and what the
        // straight step has missed.
        let tried = self.steps(0.0, None);
        let now = self.products(&tried, 0.0);
        let centre = now * (self.products(&tried, tried.length) / now).powi(3).clamp(1e-6, 1.0);
        let step = self.steps(centre, Some(&tried));
        if step.unknowns.iter().any(|s| !s.is_finite()) {
            return false;
        }
        let length = (0.995 * step.length).min(1.0);
        for (a, s) in self.at.iter_mut().zip(&step.unknowns) {
            *a += length * s;
        }
        for (rule, [slack, price, over]) in self.rules.iter_mut().zip(step.rules) {
            rule.slack += length * slack;
            rule.price += length * price;
            if rule.fine.is_finite() {
                rule.over += length * over;
                rule.left -= length * price;
            }
        }
        for (i, stack) in self.stacks.iter_mut().enumerate() {
            stack.go(step.prices[i], &step.layers[self.begins[i]..self.begins[i] + stack.layers.len()], length);
        }
        true
    }

    /// `aim`: what the products of slacks and prices are to become. `before`: a first attempt, whose errors are to be corrected
    fn steps(&self, aim: f64, before: Option<&Step>) -> Step {
        let aims = |i: usize| before.map_or([aim; 2], |b| [aim - b.rules[i][0] * b.rules[i][1], aim + b.rules[i][2] * b.rules[i][1]]);
        let earlier = |i: usize| &before.map_or(&self.none, |b| &b.layers)[self.begins[i]..self.begins[i] + self.stacks[i].layers.len()];
        let here: Vec<f64> = self.heights();
        let wants: Vec<(f64, f64)> = self.stacks.iter().enumerate().map(|(i, s)| s.wants(aim, earlier(i))).collect();
        let mut forces: Vec<(f64, f64)> = self.stacks.iter().enumerate().map(|(i, s)| s.push(here[i], wants[i])).map(|(z, e)| (-z, -e)).collect();
        let mut right = vec![0.0; self.at.len()];
        let sums = self.sums();
        for (which, rule) in self.rules.iter().enumerate() {
            let (off, stiff) = rule.off(sums[which], aims(which));
            let push = rule.sign * (rule.price + stiff * off);
            rule.terms().for_each(|(i, a)| *(if rule.of_heights { &mut forces[i].0 } else { &mut right[i] }) -= a * push);
        }
        let unknowns = self.system.solve(&forces, right);
        let changes: Vec<(f64, f64)> = (0..self.stacks.len()).map(|i| self.system.station(i, &unknowns)).collect();
        let follow = |(which, rule): (usize, &Rule)| {
            let change = rule.terms().map(|(i, f)| f * if rule.of_heights { changes[i].0 } else { unknowns[i] }).sum();
            rule.follow(sums[which], change, aims(which))
        };
        let rules: Vec<[f64; 3]> = self.rules.iter().enumerate().map(follow).collect();
        let mut layers = Vec::with_capacity(self.none.len());
        let mut prices = Vec::with_capacity(self.stacks.len());
        for (i, stack) in self.stacks.iter().enumerate() {
            prices.push(stack.follow(here[i], changes[i], wants[i].0, aim, earlier(i), &mut layers));
        }
        // How far one can go until something would become 0
        let mut length: f64 = 1.0;
        let mut stop = |(value, change): (f64, f64)| {
            if value + length * change < 0.0 {
                length = -value / change;
            }
        };
        self.rules.iter().zip(&rules).for_each(|(rule, moves)| rule.positive(*moves).into_iter().for_each(&mut stop));
        self.stacks.iter().flat_map(|s| &s.layers).zip(&layers).for_each(|(f, m)| f.positive(m).into_iter().for_each(&mut stop));
        Step { unknowns, rules, prices, layers, length }
    }

    /// The mean of all products of slacks and prices after a part of a step
    fn products(&self, step: &Step, length: f64) -> f64 {
        let after = |(value, change): (f64, f64)| value + length * change;
        let rule = |(rule, moves): (&Rule, &[f64; 3])| {
            let [slack, price, over, left] = rule.positive(*moves).map(after);
            slack * price + if rule.fine.is_finite() { over * left } else { 0.0 }
        };
        let layer = |(f, m): (&Filled, &Move)| {
            let [full, empty_price, left, full_price] = f.positive(m).map(after);
            full * empty_price + left * full_price
        };
        let layers = self.stacks.iter().flat_map(|s| &s.layers).zip(&step.layers).map(layer).sum::<f64>();
        (self.rules.iter().zip(&step.rules).map(rule).sum::<f64>() + layers) / self.pairs as f64
    }
}

/// Cholesky's decomposition, in place in the lower half
pub fn decompose(m: &mut [Vec<f64>]) {
    for i in 0..m.len() {
        let (before, rest) = m.split_at_mut(i);
        let row = &mut rest[0];
        for j in 0..i {
            let sum: f64 = row[..j].iter().zip(&before[j][..j]).map(|(a, b)| a * b).sum();
            row[j] = (row[j] - sum) / before[j][j];
        }
        let sum: f64 = row[..i].iter().map(|a| a * a).sum();
        row[i] = (row[i] - sum).max(1e-12 * row[i].abs()).max(1e-300).sqrt();
    }
}

pub fn divide(m: &[Vec<f64>], right: &mut [f64]) {
    let n = right.len();
    for i in 0..n {
        let sum: f64 = m[i][..i].iter().zip(&right[..i]).map(|(a, b)| a * b).sum();
        right[i] = (right[i] - sum) / m[i][i];
    }
    for i in (0..n).rev() {
        right[i] /= m[i][i];
        let value = right[i];
        right[..i].iter_mut().zip(&m[i]).for_each(|(r, a)| *r -= a * value);
    }
}

pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
