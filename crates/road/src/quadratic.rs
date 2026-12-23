//! Small quadratic problems with limits, solved by an interior-point method.

use crate::interior::{decompose, divide, dot};

/// A sum of a few unknowns times factors that must not be greater than the limit. The limit is at least 0, so that doing nothing is allowed.
#[derive(Clone, Debug)]
pub struct Limit {
    pub terms: Vec<(usize, f64)>,
    pub limit: f64,
}

impl Limit {
    fn sum(&self, x: &[f64]) -> f64 {
        self.terms.iter().map(|(i, f)| f * x[*i]).sum()
    }
}

/// The `x` with the least `slope * x + x * bend * x / 2` within all limits. `bend` has to be positive definite. Also gives a price for each limit.
pub fn least(bend: &[Vec<f64>], slope: &[f64], limits: &[Limit]) -> Option<(Vec<f64>, Vec<f64>)> {
    let (n, m) = (slope.len(), limits.len());
    let size = slope.iter().fold(1e-9, |a: f64, b| a.max(b.abs()));
    let mut x = vec![0.0; n];
    let mut slack: Vec<f64> = limits.iter().map(|l| l.limit.max(1e-3)).collect();
    let mut price: Vec<f64> = slack.iter().map(|s| 0.1 * size / s.max(0.1)).collect();
    for _ in 0..60 {
        // What is left to be done: the slope should be balanced by the prices, and the slacks should fill the limits.
        let mut pull: Vec<f64> = bend.iter().zip(slope).map(|(row, g)| dot(row, &x) + g).collect();
        limits.iter().zip(&price).for_each(|(l, p)| l.terms.iter().for_each(|(i, f)| pull[*i] += f * p));
        let miss: Vec<f64> = limits.iter().zip(&slack).map(|(l, s)| l.sum(&x) + s - l.limit).collect();
        let gap = dot(&slack, &price) / m.max(1) as f64;
        let worst = pull.iter().fold(0.0, |a: f64, b| a.max(b.abs())) / size;
        if worst < 1e-8 && gap < 1e-9 * size && miss.iter().all(|r| r.abs() < 1e-8) {
            return Some((x, price));
        }
        let mut matrix = bend.to_vec();
        for (l, (s, p)) in limits.iter().zip(slack.iter().zip(&price)) {
            for (i, a) in &l.terms {
                for (j, b) in l.terms.iter().filter(|(j, _)| j <= i) {
                    matrix[*i][*j] += a * b * p / s;
                }
            }
        }
        decompose(&mut matrix);
        // Slack times price should become `aim`.
        let step = |aims: &dyn Fn(usize) -> f64| {
            let mut right: Vec<f64> = pull.iter().map(|p| -p).collect();
            for (k, l) in limits.iter().enumerate() {
                let push = (aims(k) - slack[k] * price[k] + price[k] * miss[k]) / slack[k];
                l.terms.iter().for_each(|(i, f)| right[*i] -= f * push);
            }
            divide(&matrix, &mut right);
            let slacks: Vec<f64> = limits.iter().zip(&miss).map(|(l, r)| -r - l.sum(&right)).collect();
            let prices: Vec<f64> = (0..m).map(|k| (aims(k) - slack[k] * price[k] - price[k] * slacks[k]) / slack[k]).collect();
            (right, slacks, prices)
        };
        let far = |values: &[f64], changes: &[f64]| values.iter().zip(changes).filter(|(_, c)| **c < 0.0).map(|(v, c)| -v / c).fold(1.0, f64::min);
        let (_, slacks, prices) = step(&|_| 0.0);
        let part = far(&slack, &slacks).min(far(&price, &prices));
        let after: f64 = (0..m).map(|k| (slack[k] + part * slacks[k]) * (price[k] + part * prices[k])).sum::<f64>() / m.max(1) as f64;
        let aim = gap * (after / gap).powi(3).min(1.0);
        let (way, slacks, prices) = step(&|k| aim - slacks[k] * prices[k]);
        let part = (0.995 * far(&slack, &slacks).min(far(&price, &prices))).min(1.0);
        for (value, change) in x.iter_mut().zip(&way).chain(slack.iter_mut().zip(&slacks)).chain(price.iter_mut().zip(&prices)) {
            *value += part * change;
        }
        if x.iter().any(|x| !x.is_finite()) {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_solved_by_hand() {
        // The point of a corner that is nearest to (3, 2)
        let bend = vec![vec![1.0, 0.0], vec![0.0, 1.0]];
        let limit = |terms: &[(usize, f64)], limit| Limit { terms: terms.to_vec(), limit };
        let limits = [limit(&[(0, 1.0), (1, 1.0)], 2.0), limit(&[(0, 1.0)], 1.2), limit(&[(1, -1.0)], 0.0)];
        let (x, price) = least(&bend, &[-3.0, -2.0], &limits).unwrap();
        assert!((x[0] - 1.2).abs() < 1e-6 && (x[1] - 0.8).abs() < 1e-6, "{x:?}");
        assert!((price[0] - 1.2).abs() < 1e-5 && (price[1] - 0.6).abs() < 1e-5 && price[2].abs() < 1e-5, "{price:?}");
        // Without limits in the way
        let (x, _) = least(&bend, &[-0.5, -0.4], &limits).unwrap();
        assert!((x[0] - 0.5).abs() < 1e-6 && (x[1] - 0.4).abs() < 1e-6);
    }

    #[test]
    fn nothing_near_is_better() {
        // Pseudo-random problems: no other allowed point may be better.
        let mut seed = 7_u64;
        let mut random = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as f64 / f64::from(1_u32 << 30) - 1.0
        };
        for _ in 0..30 {
            let n = 12;
            let root: Vec<Vec<f64>> = (0..n).map(|_| (0..n).map(|_| random()).collect()).collect();
            let bend: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| dot(&root[i], &root[j]) + if i == j { 0.1 } else { 0.0 }).collect()).collect();
            let slope: Vec<f64> = (0..n).map(|_| 5.0 * random()).collect();
            let mut limits: Vec<Limit> =
                (0..2 * n).map(|i| Limit { terms: vec![(i / 2, if i % 2 == 0 { 1.0 } else { -1.0 })], limit: 0.7 }).collect();
            limits.extend((0..9).map(|_| Limit { terms: (0..4).map(|i| (3 * i, random())).collect(), limit: random().max(0.0) }));
            let (x, _) = least(&bend, &slope, &limits).unwrap();
            let value = |x: &[f64]| dot(x, &slope) + 0.5 * bend.iter().zip(x).map(|(row, a)| a * dot(row, x)).sum::<f64>();
            assert!(limits.iter().all(|l| l.sum(&x) <= l.limit + 1e-6));
            for _ in 0..200 {
                let other: Vec<f64> = x.iter().map(|x| x + 0.1 * random()).collect();
                if limits.iter().all(|l| l.sum(&other) <= l.limit) {
                    assert!(value(&other) >= value(&x) - 1e-6);
                }
            }
        }
    }
}
