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

use crate::interior::{Interior, Rule, System, decompose, divide};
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

impl Prices {
    /// What earth prices must obey. `index`: where the price of a station is among the unknowns
    pub(crate) fn rules(&self, stations: usize, step: f64, index: impl Fn(usize) -> usize) -> Vec<Rule> {
        let mut rules = Vec::with_capacity(4 * stations);
        for i in 0..stations {
            if i + 1 < stations {
                rules.push(Rule::of_prices(&[(index(i), -1.0), (index(i + 1), 1.0)], step * self.haul));
                rules.push(Rule::of_prices(&[(index(i), 1.0), (index(i + 1), -1.0)], step * self.haul));
            }
            rules.push(Rule::of_prices(&[(index(i), 1.0)], self.worth().1));
            rules.push(Rule::of_prices(&[(index(i), -1.0)], -self.worth().0));
        }
        rules
    }

    /// What earth is worth at the least and at the most. Nobody pays more for taking it away than for spreading it beside the road, nor more
    /// for bringing it than for digging a cut wider. This also makes every part of the cost convex, so the best profile can be found.
    pub fn worth(&self) -> (f64, f64) {
        (-self.waste.min(self.fill), self.borrow.min(self.cut / self.yields))
    }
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
    /// Between which heights the road has to be; infinite where that does not matter
    pub lowest: f64,
    pub highest: f64,
}

impl Limits {
    /// The rules for the height of one station: which way, and how far
    pub fn heights(&self) -> impl Iterator<Item = (f64, f64)> {
        [(1.0, self.highest), (-1.0, -self.lowest)].into_iter().filter(|(_, limit)| limit.is_finite())
    }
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
    /// Legs of the road that lie above each other
    pub pairs: &'a [Pair],
}

/// A station that has another part of the road beside it. The ground between them must not become steeper than a fill can be, so one may be
/// only so much higher than the other.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub a: usize,
    /// The place on the other leg lies between this station and the next one, at `part` of the way.
    pub b: usize,
    pub part: f64,
    /// In metres
    pub limit: f64,
}

impl Pair {
    /// How much higher one leg is than the other
    pub fn apart(&self, heights: &[f64]) -> f64 {
        (heights[self.b] + self.part * (heights[self.b + 1] - heights[self.b]) - heights[self.a]).abs()
    }

    pub fn terms(&self, sign: f64) -> [(usize, f64); 3] {
        [(self.a, -sign), (self.b, sign * (1.0 - self.part)), (self.b + 1, sign * self.part)]
    }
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
    /// Prices of the limits for each pair, first for the second leg being higher
    pub pairs: Vec<(f64, f64)>,
    /// For being as low and as high as possible at each station; nothing where there is no such limit
    pub lowest: Vec<f64>,
    pub highest: Vec<f64>,
    /// How many cubic metres are carried from each station to the next, in either direction. The proof does not need it.
    pub carried: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub heights: Vec<f64>,
    pub cost: f64,
    pub certificate: Certificate,
    /// No profile costs less than this.
    pub bound: f64,
    /// By how much limits are exceeded, in metres of height and in all, and what is paid for that. 0 unless it was allowed
    pub over: f64,
    pub fine: f64,
    pub rounds: usize,
}

/// Where earth goes, in cubic metres as they are in a fill
#[derive(Clone, Debug)]
pub struct Moves {
    /// What earth is worth at each station
    pub earth: Vec<f64>,
    /// How much is carried from each station to the next, below 0 if it goes the other way
    pub onward: Vec<f64>,
    /// How much is brought to each station from elsewhere, below 0 if it is taken away
    pub outside: Vec<f64>,
}

/// A symmetric matrix in which each unknown is coupled with the next four only
#[derive(Default)]
struct Band {
    rows: Vec<[f64; 5]>,
}

impl Band {
    fn new(n: usize) -> Band {
        Band { rows: vec![[0.0; 5]; n] }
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
    }

    /// Gauss's elimination without exchanging rows. That is safe here: the heights alone give a positive definite matrix and the earth
    /// prices alone a negative definite one, and then no pivot can become 0. Afterwards each row is divided by its pivot.
    fn eliminate(&mut self) {
        let n = self.rows.len();
        for i in 0..n {
            let row = self.rows[i];
            for a in 1..5.min(n - i) {
                let factor = row[a] / row[0];
                self.rows[i][a] = factor;
                for b in a..5.min(n - i) {
                    self.rows[i + a][b - a] -= factor * row[b];
                }
            }
        }
    }

    /// The solution, after `eliminate`
    fn solve(&self, mut right: Vec<f64>) -> Vec<f64> {
        let n = self.rows.len();
        for i in 0..n {
            for a in 1..5.min(n - i) {
                right[i + a] -= self.rows[i][a] * right[i];
            }
        }
        for i in (0..n).rev() {
            let known: f64 = (1..5.min(n - i)).map(|a| self.rows[i][a] * right[i + a]).sum();
            right[i] = right[i] / self.rows[i][0] - known;
        }
        right
    }
}

struct Far {
    terms: [(usize, f64); 4],
    /// What it would do alone
    alone: Vec<f64>,
}

/// Heights and earth prices of all stations are the unknowns, in turn. The first and the last height stay.
#[derive(Default)]
struct Free {
    band: Band,
    /// Rules between stations that are far apart do not fit into the band. They change the solution by a mix of a few others (Woodbury's
    /// formula).
    far: Vec<Far>,
    /// How much of each, as a decomposed matrix
    mix: Vec<Vec<f64>>,
}

impl Free {
    fn along(terms: &[(usize, f64); 4], unknowns: &[f64]) -> f64 {
        terms.iter().map(|(i, f)| f * unknowns[*i]).sum()
    }
}

impl System for Free {
    fn prepare(&mut self, stations: &[(f64, f64, f64)], rules: &[Rule], stiff: &[f64]) {
        let n = stations.len();
        self.band = Band::new(2 * n);
        let mut softs = Vec::new();
        self.far.clear();
        for (i, (zz, ze, ee)) in stations.iter().enumerate() {
            self.band.add(2 * i, 2 * i, *zz);
            self.band.add(2 * i, 2 * i + 1, *ze);
            self.band.add(2 * i + 1, 2 * i + 1, *ee);
        }
        for (rule, stiff) in rules.iter().zip(stiff) {
            if rule.of_heights {
                let mut terms = [(0, 0.0); 4];
                terms.iter_mut().zip(rule.terms()).for_each(|(t, (i, f))| *t = (2 * i, f));
                // The first and the last height stay.
                terms.iter_mut().filter(|t| t.0 == 0 || t.0 == 2 * n - 2).for_each(|t| t.1 = 0.0);
                self.far.push(Far { terms, alone: Vec::new() });
                softs.push(1.0 / stiff);
                continue;
            }
            for (i, a) in rule.terms() {
                for (j, b) in rule.terms().filter(|(j, _)| *j >= i) {
                    self.band.add(i, j, a * b * stiff);
                }
            }
        }
        self.band.fix(0);
        self.band.fix(2 * n - 2);
        self.band.eliminate();
        for Far { terms, alone } in &mut self.far {
            let mut right = vec![0.0; 2 * n];
            terms.iter().for_each(|(i, f)| right[*i] += f);
            *alone = self.band.solve(right);
        }
        let row = |(i, one): (usize, &Far)| {
            let mut row: Vec<f64> = self.far.iter().map(|other| Free::along(&one.terms, &other.alone)).collect();
            row[i] += softs[i];
            row
        };
        self.mix = self.far.iter().enumerate().map(row).collect();
        decompose(&mut self.mix);
    }

    fn solve(&self, stations: &[(f64, f64)], mut unknowns: Vec<f64>) -> Vec<f64> {
        for (i, (z, earth)) in stations.iter().enumerate() {
            unknowns[2 * i] += z;
            unknowns[2 * i + 1] += earth;
        }
        let last = unknowns.len() - 2;
        (unknowns[0], unknowns[last]) = (0.0, 0.0);
        let mut all = self.band.solve(unknowns);
        let mut parts: Vec<f64> = self.far.iter().map(|one| Free::along(&one.terms, &all)).collect();
        divide(&self.mix, &mut parts);
        for (Far { alone, .. }, part) in self.far.iter().zip(parts) {
            all.iter_mut().zip(alone).for_each(|(a, f)| *a -= part * f);
        }
        all
    }

    fn station(&self, i: usize, unknowns: &[f64]) -> (f64, f64) {
        (unknowns[2 * i], unknowns[2 * i + 1])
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

/// More rounds than that do not help.
pub(crate) const ROUNDS: usize = 60;

impl Problem<'_> {
    /// How many metres of road each station stands for
    pub(crate) fn share(&self, i: usize) -> f64 {
        if i == 0 || i + 1 == self.sections.len() { 0.5 * self.step } else { self.step }
    }

    /// What a profile costs: digging, filling, and carrying as cheaply as possible.
    pub fn cost(&self, heights: &[f64]) -> f64 {
        self.cost_of(&self.areas(heights))
    }

    /// Cut and fill at each station, as the tables have them
    pub fn areas(&self, heights: &[f64]) -> Vec<(f64, f64)> {
        self.sections.iter().zip(heights).map(|(section, z)| (section.cut(*z).value, section.fill(*z).value)).collect()
    }

    /// What it costs to dig and to fill these areas, and to carry the earth as cheaply as possible
    pub fn cost_of(&self, areas: &[(f64, f64)]) -> f64 {
        let p = &self.prices;
        let moved: f64 = areas.iter().enumerate().map(|(i, (cut, fill))| self.share(i) * (p.cut * cut + p.fill * fill)).sum();
        moved + self.carrying(&self.need(areas))
    }

    /// The least cost of bringing earth to where it is needed and taking away what is left over
    pub fn carrying(&self, need: &[f64]) -> f64 {
        let (lowest, highest) = self.prices.worth();
        let mut all = Carrying { lowest, highest, value: 0.0, slope: 0.0, kinks: Vec::new() };
        for (i, n) in need.iter().enumerate() {
            if i > 0 {
                all.spread(self.prices.haul * self.step);
            }
            all.value += n * all.lowest;
            all.slope += n;
        }
        all.value_at(all.top().0)
    }

    /// What each station needs, below 0 if it has too much, in cubic metres
    pub fn need(&self, areas: &[(f64, f64)]) -> Vec<f64> {
        areas.iter().enumerate().map(|(i, (cut, fill))| self.share(i) * (fill - self.prices.yields * cut)).collect()
    }

    /// Where the earth goes, for the least cost of carrying it.
    ///
    /// The best prices tell: earth is carried only where its price rises by just what the way costs, brought only where the price is that of
    /// bringing it, and taken away only where it is that of taking it away. All that remains is to find amounts that fit together.
    pub fn moves(&self, need: &[f64]) -> Moves {
        let (n, by) = (need.len(), self.prices.haul * self.step);
        let (lowest, highest) = self.prices.worth();
        let mut all = Carrying { lowest, highest, value: 0.0, slope: 0.0, kinks: Vec::new() };
        let mut tops = Vec::with_capacity(n);
        for (i, need) in need.iter().enumerate() {
            if i > 0 {
                all.spread(by);
            }
            all.value += need * all.lowest;
            all.slope += need;
            tops.push(all.top().0);
        }
        let mut earth = tops;
        for i in (0..n - 1).rev() {
            earth[i] = earth[i].clamp(earth[i + 1] - by, earth[i + 1] + by);
        }
        // Which amounts are possible behind each station, and at each station from outside, as the least and the most
        let tiny = 1e-9 * (highest - lowest);
        let all = f64::INFINITY;
        let onward = |i: usize| match earth.get(i + 1).map_or(0.0, |next| next - earth[i]) {
            _ if i + 1 == n => (0.0, 0.0),
            _ if by <= tiny => (-all, all),
            rises if rises >= by - tiny => (0.0, all),
            rises if rises <= tiny - by => (-all, 0.0),
            _ => (0.0, 0.0),
        };
        let outside = |i: usize| (if earth[i] <= lowest + tiny { -all } else { 0.0 }, if earth[i] >= highest - tiny { all } else { 0.0 });
        let mut can = vec![(0.0, 0.0)];
        for i in 0..n {
            let ((low, high), from, to) = (can[i], outside(i), onward(i));
            let (low, high) = (low - need[i] + from.0, high - need[i] + from.1);
            can.push((low.clamp(to.0, to.1), high.clamp(to.0, to.1)));
        }
        let mut moves = Moves { earth, onward: vec![0.0; n], outside: vec![0.0; n] };
        let mut behind: f64 = 0.0;
        for i in (0..n).rev() {
            moves.onward[i] = behind;
            let before = (behind + need[i]).clamp(can[i].0, can[i].1);
            moves.outside[i] = behind + need[i] - before;
            behind = before;
        }
        moves
    }

    /// No profile within the limits costs less than this, whatever the certificate says. The better its prices, the closer it comes.
    ///
    /// Why: take any profile. Its carrying costs at least the sum of earth price times need, for all allowed earth prices. And for each limit
    /// that it obeys, price times (what is used of the limit - the limit) is not above 0, so adding that makes the sum no larger. What comes
    /// out is a sum with one part for each station, which is not below the sum of the least values of its parts.
    pub fn bound(&self, certificate: &Certificate) -> f64 {
        self.bound_with(certificate, |i, [cut, fill, tilt], fixed| match fixed {
            Some(z) => cut * self.sections[i].cut(z).value + fill * self.sections[i].fill(z).value + tilt * z,
            None => self.sections[i].least(cut, fill, tilt),
        })
    }

    /// The same, for areas from somewhere else. `least` is told a station, the factors of its cut, of its fill and of its height, and the height
    /// if that is fixed. It says the least sum.
    pub fn bound_with(&self, certificate: &Certificate, least: impl Fn(usize, [f64; 3], Option<f64>) -> f64) -> f64 {
        let (n, p, h) = (self.sections.len(), &self.prices, self.step);
        // Whatever comes in, only prices that are allowed are used.
        let mut earth: Vec<f64> = certificate.earth.iter().map(|e| e.clamp(p.worth().0, p.worth().1)).collect();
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
        for (pair, (up, down)) in self.pairs.iter().zip(&certificate.pairs) {
            let (up, down) = (up.max(0.0), down.max(0.0));
            pair.terms(up - down).iter().for_each(|(i, f)| tilt[*i] += f);
            sum -= (up + down) * pair.limit;
        }
        for i in 1..n - 1 {
            for (sign, limit) in self.limits[i].heights() {
                let price = if sign > 0.0 { &certificate.highest } else { &certificate.lowest }[i].max(0.0);
                tilt[i] += sign * price;
                sum -= price * limit;
            }
        }
        for i in 0..n {
            let share = self.share(i);
            let (cut, fill) = (share * (p.cut - earth[i] * p.yields), share * (p.fill + earth[i]));
            let fixed = if i == 0 { Some(self.start) } else { (i == n - 1).then_some(self.end) };
            sum += least(i, [cut, fill, tilt[i]], fixed);
        }
        sum
    }

    fn rules(&self, fine: f64) -> Vec<Rule> {
        let (n, h) = (self.sections.len(), self.step);
        let mut rules = Vec::with_capacity(8 * n);
        for (i, l) in self.limits.iter().enumerate().take(n - 1) {
            rules.push(Rule::new(&[(2 * i, -1.0), (2 * i + 2, 1.0)], h * l.rise).or_pay(fine));
            rules.push(Rule::new(&[(2 * i, 1.0), (2 * i + 2, -1.0)], h * l.fall).or_pay(fine));
        }
        for (i, l) in self.limits.iter().enumerate().take(n - 1).skip(1) {
            let bend = |sign: f64| [(2 * i - 2, sign), (2 * i, -2.0 * sign), (2 * i + 2, sign)];
            rules.push(Rule::new(&bend(-1.0), h * h * l.crest).or_pay(fine));
            rules.push(Rule::new(&bend(1.0), h * h * l.sag).or_pay(fine));
        }
        for pair in self.pairs {
            for sign in [1.0, -1.0] {
                rules.push(Rule::of_heights(&pair.terms(sign), pair.limit).or_pay(fine));
            }
        }
        rules.extend(self.prices.rules(n, h, |i| 2 * i + 1));
        for (i, l) in self.limits.iter().enumerate().take(n - 1).skip(1) {
            rules.extend(l.heights().map(|(sign, limit)| Rule::new(&[(2 * i, sign)], limit).or_pay(fine)));
        }
        rules
    }

    /// The best profile, or `None` if the limits cannot be obeyed.
    ///
    /// `tolerance`: how much dearer than the bound the result may be, as a share of the cost.
    pub fn solve(&self, tolerance: f64) -> Option<Profile> {
        self.solve_with(tolerance, f64::INFINITY)
    }

    /// The same, but limits may be exceeded, for so much money per metre of height. Then there always is a profile, and where nothing that
    /// obeys the limits is possible, it shows by how much they are missed.
    pub fn solve_with(&self, tolerance: f64, fine: f64) -> Option<Profile> {
        let n = self.sections.len();
        assert!(n >= 3 && self.limits.len() == n, "a profile needs three stations, and limits for each");
        // To begin with, the road follows the ground, but smoothly, and earth has the price in the middle.
        let (lowest, highest) = self.prices.worth();
        let even: Vec<f64> = self.sections.iter().map(Section::even).collect();
        let around = ((100.0 / self.step) as usize).max(1);
        // Heights and earth prices, in turn
        let at: Vec<f64> = (0..n)
            .flat_map(|i| {
                let near = around.min(i).min(n - 1 - i);
                let mean = even[i - near..=i + near].iter().sum::<f64>() / (2 * near + 1) as f64;
                let z = if i == 0 {
                    self.start
                } else if i == n - 1 {
                    self.end
                } else {
                    mean
                };
                [z, 0.5 * (highest + lowest)]
            })
            .collect();
        let shares = (0..n).map(|i| self.share(i)).collect();
        let system = Free::default();
        let mut inside = Interior::new(system, at, self.rules(fine), vec![0.0; n], self.sections, shares, self.prices);
        let mut best: Option<Profile> = None;
        for round in 1..=ROUNDS {
            if !inside.round() {
                break;
            }
            // What the proof will miss, about. Making it takes a while, so not before it can be good enough.
            let heights = inside.heights();
            let cost = self.cost(&heights);
            if inside.excess() < 1e-7 && (inside.gap() < 20.0 * tolerance * cost.abs() || round == ROUNDS) {
                let (over, fine) = inside.fined();
                let certificate = self.certificate(&inside.at, &inside.rules);
                let bound = self.bound(&certificate);
                let done = cost + fine - bound <= tolerance * cost.abs();
                let bound = best.as_ref().map_or(bound, |b| b.bound.max(bound));
                if best.as_ref().is_none_or(|b| cost + fine < b.cost + b.fine || bound > b.bound) {
                    best = Some(Profile { heights, cost, certificate, bound, over, fine, rounds: round });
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
        let pairs = bends + 2 * (n - 2);
        let earth = pairs + 2 * self.pairs.len();
        // At last those for single heights
        let mut last = rules.len();
        let (mut lowest, mut highest) = (vec![0.0; n], vec![0.0; n]);
        for i in (1..n - 1).rev() {
            for (sign, _) in self.limits[i].heights().collect::<Vec<_>>().into_iter().rev() {
                last -= 1;
                let prices = if sign > 0.0 { &mut highest } else { &mut lowest };
                prices[i] = price(last);
            }
        }
        let around = |i: usize, which: usize| if i == 0 || i == n - 1 { 0.0 } else { price(bends + 2 * (i - 1) + which) };
        Certificate {
            earth: at.iter().skip(1).step_by(2).copied().collect(),
            pairs: (0..self.pairs.len()).map(|i| (price(pairs + 2 * i), price(pairs + 2 * i + 1))).collect(),
            rise: (0..n - 1).map(|i| price(2 * i)).collect(),
            fall: (0..n - 1).map(|i| price(2 * i + 1)).collect(),
            crest: (0..n).map(|i| around(i, 0)).collect(),
            sag: (0..n).map(|i| around(i, 1)).collect(),
            lowest,
            highest,
            carried: (0..n - 1).map(|i| price(earth + 4 * i) + price(earth + 4 * i + 1)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::section::tests::level;

    const PRICES: Prices = Prices { cut: 6.0, fill: 4.0, borrow: 12.0, waste: 5.0, haul: 0.004, yields: 0.9 };
    const LIMITS: Limits = Limits { rise: 0.08, fall: 0.08, crest: 0.0015, sag: 0.002, lowest: f64::NEG_INFINITY, highest: f64::INFINITY };

    fn problem<'a>(sections: &'a [Section], limits: &'a [Limits], start: f64, end: f64) -> Problem<'a> {
        Problem { step: 20.0, sections, limits, prices: PRICES, start, end, pairs: &[] }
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

    #[test]
    fn legs_above_each_other_keep_their_distance() {
        let n = 200;
        let ground = hills(n);
        let sections: Vec<Section> = ground.iter().map(|g| level(*g)).collect();
        let limits = vec![LIMITS; n];
        let free = problem(&sections, &limits, ground[0], ground[n - 1]);
        let alone = free.solve(1e-6).unwrap();
        let pairs: Vec<Pair> = (10..40).map(|a| Pair { a, b: 150 - a, part: 0.3, limit: 4.0 }).collect();
        assert!(pairs.iter().any(|p| p.apart(&alone.heights) > 10.0));
        let bound = Problem { pairs: &pairs, ..free };
        let p = bound.solve(1e-6).unwrap();
        println!("with legs: {:.0} at least {:.0} instead of {:.0}, {} rounds", p.cost, p.bound, alone.cost, p.rounds);
        assert!(pairs.iter().all(|pair| pair.apart(&p.heights) < 4.0 + 1e-6));
        assert!(p.cost > alone.cost * 1.001 && p.cost - p.bound < 1e-5 * p.cost);
        // Whoever may pay for it does so only where that is cheaper.
        let paid = bound.solve_with(1e-6, 500.0).unwrap();
        assert!(paid.over > 0.0 && paid.cost + paid.fine < p.cost && paid.cost + paid.fine - paid.bound < 1e-5 * p.cost);
    }

    #[test]
    fn earth_goes_where_it_is_said_to_and_costs_as_much() {
        let mut seed = 7_u64;
        let mut roll = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        for round in 0..300 {
            let n = 3 + roll(40) as usize;
            // Whole numbers make many prices equal, which is the hard case.
            let need: Vec<f64> = (0..n).map(|_| roll(41) as f64 - 20.0).collect();
            let prices = Prices { borrow: 1.0 + roll(9) as f64, waste: roll(6) as f64, haul: 0.05 * roll(12) as f64, ..PRICES };
            let (sections, limits) = (vec![level(0.0); n], vec![LIMITS; n]);
            let problem = Problem { prices, ..problem(&sections, &limits, 0.0, 0.0) };
            let m = problem.moves(&need);
            let mut comes = 0.0;
            let mut cost = 0.0;
            for i in 0..n {
                assert!((comes + m.outside[i] - need[i] - m.onward[i]).abs() < 1e-6, "round {round}, station {i}");
                comes = m.onward[i];
                cost += prices.haul * 20.0 * comes.abs() + prices.worth().1 * m.outside[i].max(0.0) - prices.worth().0 * (-m.outside[i]).max(0.0);
            }
            assert_eq!(comes, 0.0);
            assert!((cost - problem.carrying(&need)).abs() < 1e-6, "round {round}: {cost} {}", problem.carrying(&need));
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
            let prices = Prices {
                haul: 0.05 * f64::from(1 + roll(12)),
                borrow: f64::from(1 + roll(9)),
                waste: f64::from(roll(6)),
                cut: 100.0,
                fill: 100.0,
                yields: 0.9,
            };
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
        // Behind the legs, it has to lie 1 to 5 metres below the ground
        let near = |(i, g): (usize, &f64)| if i > 48 { Limits { lowest: g - 5.0, highest: g - 1.0, ..LIMITS } } else { LIMITS };
        let limits: Vec<Limits> = ground.iter().enumerate().map(near).collect();
        let pairs: Vec<Pair> = (5..20).map(|a| Pair { a, b: 50 - a, part: 0.6, limit: 5.0 }).collect();
        let problem = Problem { pairs: &pairs, ..problem(&sections, &limits, ground[0], ground[59]) };
        let best = problem.solve(1e-6).unwrap();
        assert!(best.certificate.pairs.iter().any(|p| p.0.max(p.1) > 1.0));
        assert!(best.certificate.highest.iter().chain(&best.certificate.lowest).filter(|p| **p > 1.0).count() > 2);
        assert!(best.heights.iter().zip(&ground).take(59).skip(49).all(|(z, g)| *z < g - 1.0 + 1e-6 && *z > g - 5.0 - 1e-6));
        for scale in [0.0, 0.5, 0.99, 1.01, 2.0, -1.0] {
            let c = &best.certificate;
            let changed = |v: &Vec<f64>| v.iter().map(|x| x * scale).collect();
            let other = Certificate {
                earth: changed(&c.earth),
                rise: changed(&c.rise),
                fall: changed(&c.fall),
                crest: changed(&c.crest),
                sag: changed(&c.sag),
                pairs: c.pairs.iter().map(|p| (p.0 * scale, p.1 * scale)).collect(),
                lowest: changed(&c.lowest),
                highest: changed(&c.highest),
                carried: Vec::new(),
            };
            assert!(problem.bound(&other) <= best.cost);
        }
    }

    #[test]
    fn says_when_it_is_too_steep() {
        let (sections, limits) = (vec![level(0.0); 20], vec![LIMITS; 20]);
        assert!(problem(&sections, &limits, 0.0, 39.0).solve(1e-6).is_none());
        assert!(problem(&sections, &limits, 0.0, 29.0).solve(1e-6).is_some());
        // 19 steps of 1.6 metres: 39 metres are 8.6 too many, and one can pay for them.
        let p = problem(&sections, &limits, 0.0, 39.0).solve_with(1e-6, 1e6).unwrap();
        assert!((p.over - 8.6).abs() < 1e-3 && (p.fine - 8.6e6).abs() < 1e3, "{} {}", p.over, p.fine);
        // Where limits can be obeyed, a high enough fine changes nothing.
        let strict = problem(&sections, &limits, 0.0, 25.0).solve(1e-7).unwrap();
        let free = problem(&sections, &limits, 0.0, 25.0).solve_with(1e-7, 1e6).unwrap();
        assert!((strict.cost - free.cost - free.fine).abs() < 1e-5 * strict.cost, "{} {} {}", strict.cost, free.cost, free.fine);
    }
}
