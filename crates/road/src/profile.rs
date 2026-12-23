//! The best heights for a road whose line is fixed: how high should it be at each place so that digging, filling and carrying earth cost
//! the least, without being too steep or too sharply curved anywhere?
//!
//! The heights at stations of equal distance are the unknowns. Earth has a price at each station: what one cubic metre more would save
//! there. Prices of neighbours differ by no more than it costs to carry earth from one to the other, and nowhere is earth dearer than
//! bringing it from elsewhere or cheaper than taking it away. The dearest such prices are what carrying costs at the least (this is the
//! dual of the transport problem), so the answer is where heights at least cost meet prices at most cost.
//!
//! An interior-point method finds that place. Each of its steps solves a system in which only near neighbours are coupled, so the time grows
//! only with the length of the road.
//!
//! Its result also comes with a proof. For *any* earth prices within their limits and *any* prices for being steep or curved, [`Problem::bound`]
//! is less than the cost of every possible profile: it is a sum of minima, one for each station, that everybody can check. If it is
//! close to the cost of the profile that was found, that one is close to the best.

use crate::section::Section;

/// What things cost, in money for a cubic metre
#[derive(Clone, Copy, Debug)]
pub struct Prices {
    /// Digging away, and building up and compacting
    pub cut: f64,
    pub fill: f64,
    /// Bringing earth from elsewhere, and taking it away for good
    pub borrow: f64,
    pub waste: f64,
    /// Carrying it one metre along the road
    pub haul: f64,
    /// How many cubic metres of fill one cubic metre of cut makes
    pub yields: f64,
}

/// What the heights have to obey between two stations, or around one
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The steepest rise and the steepest descent, both positive, as a ratio
    pub rise: f64,
    pub fall: f64,
    /// The most that the slope may change in a metre: down on a crest and up in a sag, both positive
    pub crest: f64,
    pub sag: f64,
}

pub struct Problem<'a> {
    /// The distance between stations
    pub step: f64,
    pub sections: &'a [Section],
    /// One for each station; what holds for slopes there holds up to the next one.
    pub limits: &'a [Limits],
    pub prices: Prices,
    pub start: f64,
    pub end: f64,
}

/// Prices that prove how cheap a profile can be at best. All but `earth` are at least 0.
#[derive(Clone, Debug, Default)]
pub struct Certificate {
    /// For a cubic metre of earth at each station
    pub earth: Vec<f64>,
    /// For being as steep as possible, up and down, between each station and the next
    pub rise: Vec<f64>,
    pub fall: Vec<f64>,
    /// For being as curved as possible at each station; nothing at the first and the last
    pub crest: Vec<f64>,
    pub sag: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub heights: Vec<f64>,
    pub cost: f64,
    pub certificate: Certificate,
    /// No profile costs less than this.
    pub bound: f64,
    pub rounds: usize,
}

/// An inequality `sum of factor * unknown <= limit` with its slack and its price. The unknowns are the height and the earth price of each
/// station, in turn, so those of the same kind are two apart.
struct Rule {
    first: usize,
    factors: [f64; 3],
    limit: f64,
    slack: f64,
    price: f64,
}

impl Rule {
    fn new(first: usize, factors: [f64; 3], limit: f64) -> Rule {
        Rule { first, factors, limit, slack: 1.0, price: 1.0 }
    }

    fn terms(&self) -> impl Iterator<Item = (usize, f64)> + use<> {
        let first = self.first;
        self.factors.into_iter().enumerate().filter(|(_, f)| *f != 0.0).map(move |(i, f)| (first + 2 * i, f))
    }

    fn sum(&self, unknowns: &[f64]) -> f64 {
        self.terms().map(|(i, f)| f * unknowns[i]).sum()
    }
}

/// A symmetric matrix in which each unknown is coupled with the next four only, and what stands on the right side
struct Band {
    rows: Vec<[f64; 5]>,
    right: Vec<f64>,
}

impl Band {
    fn new(n: usize) -> Band {
        Band { rows: vec![[0.0; 5]; n], right: vec![0.0; n] }
    }

    fn add(&mut self, i: usize, j: usize, value: f64) {
        self.rows[i.min(j)][i.abs_diff(j)] += value;
    }

    /// Makes one unknown 0.
    fn fix(&mut self, i: usize) {
        for back in 1..5.min(i + 1) {
            self.rows[i - back][back] = 0.0;
        }
        self.rows[i] = [1.0, 0.0, 0.0, 0.0, 0.0];
        self.right[i] = 0.0;
    }

    /// Gauss's elimination without exchanging rows. That is safe here: the heights alone give a positive definite matrix and the earth
    /// prices alone a negative definite one, and then no pivot can become 0.
    fn solve(mut self) -> Vec<f64> {
        let n = self.rows.len();
        for i in 0..n {
            let row = self.rows[i];
            for a in 1..5.min(n - i) {
                let factor = row[a] / row[0];
                for b in a..5.min(n - i) {
                    self.rows[i + a][b - a] -= factor * row[b];
                }
                self.right[i + a] -= factor * self.right[i];
            }
        }
        for i in (0..n).rev() {
            let known: f64 = (1..5.min(n - i)).map(|a| self.rows[i][a] * self.right[i + a]).sum();
            self.right[i] = (self.right[i] - known) / self.rows[i][0];
        }
        self.right
    }
}

/// The least cost of carrying earth, as the greatest value of `sum of price * need` for prices within their limits. While the stations are
/// added one by one, this is a function of the last price. It is concave and made of straight pieces, so its kinks are enough to know it.
struct Carrying {
    lowest: f64,
    highest: f64,
    /// The value and the slope at the lowest price
    value: f64,
    slope: f64,
    /// Prices, in order, and by how much the slope falls there
    kinks: Vec<(f64, f64)>,
}

impl Carrying {
    /// The price with the greatest value, the kinks before it, and how much of a kink there belongs to the rise
    fn top(&self) -> (f64, usize, f64) {
        if self.slope <= 0.0 {
            return (self.lowest, 0, 0.0);
        }
        let mut slope = self.slope;
        for (i, (price, fall)) in self.kinks.iter().enumerate() {
            if slope <= *fall {
                return (*price, i, slope);
            }
            slope -= fall;
        }
        (self.highest, self.kinks.len(), 0.0)
    }

    /// The value at a price that is not beyond the top
    fn value_at(&self, price: f64) -> f64 {
        let (mut at, mut slope, mut value) = (self.lowest, self.slope, self.value);
        for (kink, fall) in self.kinks.iter().take_while(|k| k.0 < price) {
            value += slope * (kink - at);
            at = *kink;
            slope -= fall;
        }
        value + slope * (price - at)
    }

    /// Now the price may be this much higher or lower than the last one.
    fn spread(&mut self, by: f64) {
        let (top, before, rising) = self.top();
        self.value = self.value_at(top.min(self.lowest + by));
        // What rises moves down by as much and what falls moves up. A kink at the top is divided between both.
        let mut kinks = Vec::with_capacity(self.kinks.len() + 1);
        kinks.extend(self.kinks[..before].iter().map(|k| (k.0 - by, k.1)));
        if rising > 0.0 {
            kinks.push((top - by, rising));
        } else if before == self.kinks.len() && self.slope > 0.0 {
            // Rises up to the highest price: from there on it is level.
            let left = self.slope - self.kinks.iter().map(|k| k.1).sum::<f64>();
            kinks.push((top - by, left));
        }
        if let Some(&(price, fall)) = self.kinks.get(before) {
            if self.slope <= 0.0 {
                kinks.push((top + by, -self.slope));
                kinks.push((price + by, fall));
            } else {
                kinks.push((price + by, fall - rising));
            }
            kinks.extend(self.kinks[before + 1..].iter().map(|k| (k.0 + by, k.1)));
        } else if self.slope < 0.0 {
            kinks.push((top + by, -self.slope));
        }
        self.slope = self.slope.max(0.0);
        // What has left the limits below has changed the slope at the lowest price.
        self.kinks.clear();
        for (price, fall) in kinks {
            if price <= self.lowest {
                self.slope -= fall;
            } else if price < self.highest && fall > 0.0 {
                self.kinks.push((price, fall));
            }
        }
    }
}

impl Problem<'_> {
    /// How many metres of road each station stands for
    fn share(&self, i: usize) -> f64 {
        if i == 0 || i + 1 == self.sections.len() { 0.5 * self.step } else { self.step }
    }

    /// What a profile costs: digging, filling, and carrying as cheaply as possible.
    pub fn cost(&self, heights: &[f64]) -> f64 {
        let p = &self.prices;
        let mut cost = 0.0;
        let mut need = Vec::with_capacity(heights.len());
        for (i, (section, z)) in self.sections.iter().zip(heights).enumerate() {
            let (cut, fill) = (self.share(i) * section.cut(*z).value, self.share(i) * section.fill(*z).value);
            cost += p.cut * cut + p.fill * fill;
            need.push(fill - p.yields * cut);
        }
        cost + self.carrying(&need)
    }

    /// The least cost of bringing earth to where it is needed and taking away what is left over
    pub fn carrying(&self, need: &[f64]) -> f64 {
        let mut all = Carrying { lowest: -self.prices.waste, highest: self.prices.borrow, value: 0.0, slope: 0.0, kinks: Vec::new() };
        for (i, n) in need.iter().enumerate() {
            if i > 0 {
                all.spread(self.prices.haul * self.step);
            }
            all.value += n * all.lowest;
            all.slope += n;
        }
        all.value_at(all.top().0)
    }

    /// No profile within the limits costs less than this, whatever the certificate says. The better its prices, the closer it comes.
    ///
    /// Why: take any profile. Its carrying costs at least the sum of earth price times need, for all allowed earth prices. And for each limit
    /// that it obeys, price times (what is used of the limit - the limit) is not above 0, so adding that makes the sum no larger. What comes
    /// out is a sum with one part for each station, which is not below the sum of the least values of its parts.
    pub fn bound(&self, certificate: &Certificate) -> f64 {
        let (n, p, h) = (self.sections.len(), &self.prices, self.step);
        // Whatever comes in, only prices that are allowed are used.
        let mut earth: Vec<f64> = certificate.earth.iter().map(|e| e.clamp(-p.waste, p.borrow)).collect();
        for i in 1..n {
            earth[i] = earth[i].clamp(earth[i - 1] - p.haul * h, earth[i - 1] + p.haul * h);
        }
        let mut tilt = vec![0.0; n];
        let mut sum = 0.0;
        for i in 0..n - 1 {
            let (rise, fall) = (certificate.rise[i].max(0.0), certificate.fall[i].max(0.0));
            tilt[i + 1] += rise - fall;
            tilt[i] -= rise - fall;
            sum -= h * (rise * self.limits[i].rise + fall * self.limits[i].fall);
        }
        for i in 1..n - 1 {
            let (crest, sag) = (certificate.crest[i].max(0.0), certificate.sag[i].max(0.0));
            for (j, factor) in [(i - 1, 1.0), (i, -2.0), (i + 1, 1.0)] {
                tilt[j] += factor * (sag - crest);
            }
            sum -= h * h * (crest * self.limits[i].crest + sag * self.limits[i].sag);
        }
        for i in 0..n {
            let share = self.share(i);
            let (cut, fill) = (share * (p.cut - earth[i] * p.yields), share * (p.fill + earth[i]));
            let section = &self.sections[i];
            sum += match i {
                0 => self.fixed(section, cut, fill, tilt[i], self.start),
                i if i == n - 1 => self.fixed(section, cut, fill, tilt[i], self.end),
                _ => section.least(cut, fill, tilt[i]),
            };
        }
        sum
    }

    fn fixed(&self, section: &Section, cut: f64, fill: f64, tilt: f64, z: f64) -> f64 {
        cut * section.cut(z).value + fill * section.fill(z).value + tilt * z
    }

    fn rules(&self) -> Vec<Rule> {
        let (n, h) = (self.sections.len(), self.step);
        let mut rules = Vec::with_capacity(10 * n);
        for (i, l) in self.limits.iter().enumerate().take(n - 1) {
            rules.push(Rule::new(2 * i, [-1.0, 1.0, 0.0], h * l.rise));
            rules.push(Rule::new(2 * i, [1.0, -1.0, 0.0], h * l.fall));
        }
        for i in 1..n - 1 {
            rules.push(Rule::new(2 * (i - 1), [-1.0, 2.0, -1.0], h * h * self.limits[i].crest));
            rules.push(Rule::new(2 * (i - 1), [1.0, -2.0, 1.0], h * h * self.limits[i].sag));
            rules.push(Rule::new(2 * i, [1.0, 0.0, 0.0], self.sections[i].highest()));
            rules.push(Rule::new(2 * i, [-1.0, 0.0, 0.0], -self.sections[i].lowest()));
        }
        for i in 0..n {
            if i + 1 < n {
                rules.push(Rule::new(2 * i + 1, [-1.0, 1.0, 0.0], h * self.prices.haul));
                rules.push(Rule::new(2 * i + 1, [1.0, -1.0, 0.0], h * self.prices.haul));
            }
            rules.push(Rule::new(2 * i + 1, [1.0, 0.0, 0.0], self.prices.borrow));
            rules.push(Rule::new(2 * i + 1, [-1.0, 0.0, 0.0], self.prices.waste));
        }
        rules
    }

    /// The best profile, or `None` if the limits cannot be obeyed.
    ///
    /// `tolerance`: how much dearer than the bound the result may be, as a share of the cost.
    pub fn solve(&self, tolerance: f64) -> Option<Profile> {
        let n = self.sections.len();
        assert!(n >= 3 && self.limits.len() == n, "a profile needs three stations, and limits for each");
        let p = &self.prices;
        // Heights and earth prices, in turn
        let mut at: Vec<f64> = (0..n)
            .flat_map(|i| {
                let straight = self.start + (self.end - self.start) * i as f64 / (n - 1) as f64;
                let s = &self.sections[i];
                let z = if i == 0 || i == n - 1 { straight } else { straight.clamp(s.lowest() + 1.0, s.highest() - 1.0) };
                [z, 0.5 * (p.borrow - p.waste)]
            })
            .collect();
        let mut rules = self.rules();
        let typical =
            (0..n).map(|i| self.share(i) * (p.cut * self.sections[i].cut(at[2 * i]).value + p.fill * self.sections[i].fill(at[2 * i]).value));
        let mut centre = typical.sum::<f64>() / n as f64 + 1.0;
        for rule in &mut rules {
            rule.slack = (rule.limit - rule.sum(&at)).max(0.1 * rule.limit.abs()).max(1e-3);
            rule.price = centre / rule.slack;
        }
        let mut best: Option<Profile> = None;
        for round in 1..=100 {
            let mut system = Band::new(2 * n);
            for i in 0..n {
                let (share, earth) = (self.share(i), at[2 * i + 1]);
                let (cut, fill) = (self.sections[i].cut(at[2 * i]), self.sections[i].fill(at[2 * i]));
                let (for_cut, for_fill) = (share * (p.cut - earth * p.yields), share * (p.fill + earth));
                system.add(2 * i, 2 * i, (for_cut * cut.bend + for_fill * fill.bend).max(1e-9 * centre));
                system.right[2 * i] -= for_cut * cut.slope + for_fill * fill.slope;
                system.add(2 * i, 2 * i + 1, share * (fill.slope - p.yields * cut.slope));
                system.right[2 * i + 1] -= share * (fill.value - p.yields * cut.value);
            }
            for rule in &rules {
                // Heights are to make the cost small and earth prices to make it large, hence the sign.
                let sign = if rule.first % 2 == 0 { 1.0 } else { -1.0 };
                let excess = rule.sum(&at) + rule.slack - rule.limit;
                let stiff = rule.price / rule.slack;
                let push = centre / rule.slack + stiff * excess;
                for (i, a) in rule.terms() {
                    system.right[i] -= sign * a * push;
                    for (j, b) in rule.terms().filter(|(j, _)| *j >= i) {
                        system.add(i, j, sign * a * b * stiff);
                    }
                }
            }
            system.fix(0);
            system.fix(2 * n - 2);
            let step = system.solve();
            if step.iter().any(|s| !s.is_finite()) {
                break;
            }
            // How far one can go until a slack or a price would become 0
            let mut length: f64 = 1.0;
            let moves: Vec<(f64, f64)> = rules
                .iter()
                .map(|rule| {
                    let excess = rule.sum(&at) + rule.slack - rule.limit;
                    let slack = -excess - rule.sum(&step);
                    let price = (centre - rule.price * (rule.slack + slack)) / rule.slack;
                    for (value, change) in [(rule.slack, slack), (rule.price, price)] {
                        if change < 0.0 {
                            length = length.min(-0.99 * value / change);
                        }
                    }
                    (slack, price)
                })
                .collect();
            for (a, s) in at.iter_mut().zip(&step) {
                *a += length * s;
            }
            for (rule, (slack, price)) in rules.iter_mut().zip(moves) {
                rule.slack += length * slack;
                rule.price += length * price;
            }
            let mean = rules.iter().map(|r| r.slack * r.price).sum::<f64>() / rules.len() as f64;
            centre = mean
                * if length > 0.9 {
                    0.1
                } else if length > 0.5 {
                    0.3
                } else {
                    0.8
                };
            let excess = rules.iter().map(|r| r.sum(&at) - r.limit).fold(0.0, f64::max);
            if excess < 1e-7 {
                let heights: Vec<f64> = at.iter().step_by(2).copied().collect();
                let certificate = self.certificate(&at, &rules);
                let (cost, bound) = (self.cost(&heights), self.bound(&certificate));
                let done = cost - bound <= tolerance * cost.abs();
                let bound = best.as_ref().map_or(bound, |b| b.bound.max(bound));
                if best.as_ref().is_none_or(|b| cost < b.cost || bound > b.bound) {
                    best = Some(Profile { heights, cost, certificate, bound, rounds: round });
                }
                if done {
                    break;
                }
            }
        }
        best
    }

    /// Reads the prices from the rules, in the order in which `rules` makes them.
    fn certificate(&self, at: &[f64], rules: &[Rule]) -> Certificate {
        let n = self.sections.len();
        let price = |i: usize| rules[i].price;
        let bends = 2 * (n - 1);
        let around = |i: usize, which: usize| if i == 0 || i == n - 1 { 0.0 } else { price(bends + 4 * (i - 1) + which) };
        Certificate {
            earth: at.iter().skip(1).step_by(2).copied().collect(),
            rise: (0..n - 1).map(|i| price(2 * i)).collect(),
            fall: (0..n - 1).map(|i| price(2 * i + 1)).collect(),
            crest: (0..n).map(|i| around(i, 0)).collect(),
            sag: (0..n).map(|i| around(i, 1)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::section::tests::level;

    const PRICES: Prices = Prices { cut: 6.0, fill: 4.0, borrow: 12.0, waste: 5.0, haul: 0.004, yields: 0.9 };
    const LIMITS: Limits = Limits { rise: 0.08, fall: 0.08, crest: 0.0015, sag: 0.002 };

    fn problem<'a>(sections: &'a [Section], limits: &'a [Limits], start: f64, end: f64) -> Problem<'a> {
        Problem { step: 20.0, sections, limits, prices: PRICES, start, end }
    }

    /// Hills and valleys that repeat themselves only after a long time
    fn hills(n: usize) -> Vec<f64> {
        (0..n).map(|i| i as f64).map(|i| 100.0 + 15.0 * (i * 0.11).sin() + 9.0 * (i * 0.27 + 1.0).sin() + 3.0 * (i * 0.9).cos()).collect()
    }

    #[test]
    fn stays_on_level_ground() {
        let (sections, limits) = (vec![level(50.0); 40], vec![LIMITS; 40]);
        let p = problem(&sections, &limits, 50.0, 50.0).solve(1e-6).unwrap();
        assert!(p.heights.iter().all(|z| (z - 50.0).abs() < 1.0), "{:?}", p.heights);
    }

    #[test]
    fn finds_the_best_profile_and_proves_it() {
        for n in [30, 200, 1500] {
            let ground = hills(n);
            let sections: Vec<Section> = ground.iter().map(|g| level(*g)).collect();
            let limits = vec![LIMITS; n];
            let problem = problem(&sections, &limits, ground[0], ground[n - 1]);
            let p = problem.solve(1e-6).unwrap();
            println!("{n}: {:.0} at least {:.0}, {} rounds", p.cost, p.bound, p.rounds);
            assert!(p.bound <= p.cost && p.cost - p.bound < 1e-5 * p.cost, "{} {}", p.cost, p.bound);
            for w in p.heights.windows(2) {
                assert!((w[1] - w[0]).abs() <= 0.08 * 20.0 + 1e-6);
            }
            for w in p.heights.windows(3) {
                let bend = w[0] - 2.0 * w[1] + w[2];
                assert!((-0.0015 * 400.0 - 1e-6..=0.002 * 400.0 + 1e-6).contains(&bend), "{bend}");
            }
        }
    }

    /// The least cost of carrying as a flow, by finding a cheaper way again and again (Bellman and Ford)
    fn carried_by_force(need: &[i32], prices: &Prices, step: f64) -> f64 {
        // Nodes: stations, then one for "elsewhere", which gives and takes everything.
        let n = need.len();
        let elsewhere = n;
        let mut flow = std::collections::HashMap::<(usize, usize), i32>::new();
        let price = |a: usize, b: usize| {
            if a == elsewhere {
                Some(prices.borrow)
            } else if b == elsewhere {
                Some(prices.waste)
            } else {
                (a.abs_diff(b) == 1).then_some(prices.haul * step)
            }
        };
        let mut total = 0.0;
        let mut left: Vec<i32> = need.to_vec();
        // One cubic metre at a time, each along the cheapest way with what is on the way already
        while let Some(to) = left.iter().position(|l| *l != 0) {
            let sign = left[to].signum();
            // Something needed: from anywhere with something left, or from elsewhere. Something left over: the same backwards.
            let mut cheapest = vec![f64::INFINITY; n + 1];
            let mut before = vec![usize::MAX; n + 1];
            cheapest[to] = 0.0;
            for _ in 0..=n {
                for a in 0..=n {
                    for b in 0..=n {
                        if a == b {
                            continue;
                        }
                        // From b to a if needed at `to` (searching backwards), from a to b otherwise
                        let (x, y) = if sign > 0 { (b, a) } else { (a, b) };
                        let Some(p) = price(x, y) else { continue };
                        let p = if flow.get(&(y, x)).copied().unwrap_or(0) > 0 { -price(y, x).unwrap() } else { p };
                        if cheapest[a] + p < cheapest[b] - 1e-12 {
                            cheapest[b] = cheapest[a] + p;
                            before[b] = a;
                        }
                    }
                }
            }
            let from = (0..=n).filter(|i| *i == elsewhere || left[*i] * sign < 0).min_by(|a, b| cheapest[*a].total_cmp(&cheapest[*b])).unwrap();
            total += cheapest[from];
            let mut at = from;
            while at != to {
                let next = before[at];
                let (x, y) = if sign > 0 { (at, next) } else { (next, at) };
                let back = flow.entry((y, x)).or_default();
                if *back > 0 {
                    *back -= 1;
                } else {
                    *flow.entry((x, y)).or_default() += 1;
                }
                at = next;
            }
            left[to] -= sign;
            if from != elsewhere {
                left[from] += sign;
            }
        }
        total
    }

    #[test]
    fn carrying_costs_what_a_flow_costs() {
        let (sections, limits) = (vec![level(0.0); 3], vec![LIMITS; 3]);
        let mut dice = 1_u32;
        for round in 0..200 {
            let mut roll = |n: u32| {
                dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (dice >> 16) % n
            };
            let n = 1 + roll(7) as usize;
            let need: Vec<i32> = (0..n).map(|_| roll(9) as i32 - 4).collect();
            let prices = Prices { haul: 0.05 * f64::from(1 + roll(12)), borrow: f64::from(1 + roll(9)), waste: f64::from(roll(6)), ..PRICES };
            let problem = Problem { prices, ..problem(&sections, &limits, 0.0, 0.0) };
            let found = problem.carrying(&need.iter().map(|n| f64::from(*n)).collect::<Vec<_>>());
            let forced = carried_by_force(&need, &prices, 20.0);
            assert!((found - forced).abs() < 1e-9, "round {round}: {need:?} {prices:?}: {found} and {forced}");
        }
    }

    #[test]
    fn a_bound_from_bad_prices_is_low_and_never_wrong() {
        let ground = hills(60);
        let sections: Vec<Section> = ground.iter().map(|g| level(*g)).collect();
        let limits = vec![LIMITS; 60];
        let problem = problem(&sections, &limits, ground[0], ground[59]);
        let best = problem.solve(1e-6).unwrap();
        for scale in [0.0, 0.5, 0.99, 1.01, 2.0, -1.0] {
            let c = &best.certificate;
            let changed = |v: &Vec<f64>| v.iter().map(|x| x * scale).collect();
            let other = Certificate {
                earth: changed(&c.earth),
                rise: changed(&c.rise),
                fall: changed(&c.fall),
                crest: changed(&c.crest),
                sag: changed(&c.sag),
            };
            assert!(problem.bound(&other) <= best.cost);
        }
    }

    #[test]
    fn says_when_it_is_too_steep() {
        let (sections, limits) = (vec![level(0.0); 20], vec![LIMITS; 20]);
        assert!(problem(&sections, &limits, 0.0, 39.0).solve(1e-6).is_none());
        assert!(problem(&sections, &limits, 0.0, 29.0).solve(1e-6).is_some());
    }
}
