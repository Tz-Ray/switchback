//! What has to be dug away and filled up at one place, depending on how high the road is there.

/// Cut and fill areas across the road at one station, for every height of the road. Between the heights in the table the widths are taken
/// as changing evenly, so the areas are parabolas, without jumps in the slope.
#[derive(Clone, Debug)]
pub struct Section {
    /// The heights in the table, from the lowest to the highest
    heights: Vec<f64>,
    cut: Side,
    fill: Side,
}

/// An area and its derivative, at each height of the table
#[derive(Clone, Debug)]
struct Side {
    area: Vec<f64>,
    slope: Vec<f64>,
}

/// A value with its first and second derivative
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Value {
    pub value: f64,
    pub slope: f64,
    pub bend: f64,
}

/// Between two heights of the table. For cut and fill: how much the area grows with the height at the bottom, and how that changes
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub thickness: f64,
    pub cut: (f64, f64),
    pub fill: (f64, f64),
}

impl Section {
    /// For each height: how wide the cut and the fill are there, and their areas. Cuts get narrower as the road rises, fills wider. Where the
    /// numbers say otherwise, which happens on uneven ground, they are corrected.
    pub fn new(heights: &[f64], widths: &[(f64, f64)], areas: &[(f64, f64)]) -> Section {
        assert!(heights.len() >= 2 && heights.len() == widths.len() && widths.len() == areas.len(), "a table needs two heights");
        assert!(heights.is_sorted_by(|a, b| a < b), "from the lowest to the highest");
        let n = heights.len();
        let mut fills: Vec<f64> = widths.iter().map(|w| w.1).collect();
        let mut cuts: Vec<f64> = widths.iter().map(|w| w.0).collect();
        for i in 1..n {
            fills[i] = fills[i].max(fills[i - 1]);
            cuts[n - 1 - i] = cuts[n - 1 - i].max(cuts[n - i]);
        }
        // The area between two heights says how the width changes in between: at first not at all and then evenly, or the other way round. One
        // more height where that changes, and the parabolas have the right widths and areas at all heights of the table.
        let mut all = vec![(heights[0], cuts[0], fills[0])];
        for i in 1..n {
            let (low, step) = (heights[i - 1], heights[i] - heights[i - 1]);
            let between = |from: f64, to: f64, area: f64| {
                let change = to - from;
                if change.abs() < 1e-9 {
                    return None;
                }
                // 0: as wide as at the beginning all the time; 1: as wide as at the end
                let part = ((area / step - from) / change).clamp(0.0, 1.0);
                Some(if part < 0.5 { (1.0 - 2.0 * part, from) } else { (2.0 * (1.0 - part), to) })
            };
            let knots = [between(cuts[i - 1], cuts[i], areas[i - 1].0 - areas[i].0), between(fills[i - 1], fills[i], areas[i].1 - areas[i - 1].1)];
            let width = |which: usize, at: f64| {
                let (from, to) = [(cuts[i - 1], cuts[i]), (fills[i - 1], fills[i])][which];
                match knots[which] {
                    None => from,
                    Some((knot, middle)) if at <= knot => from + (middle - from) * if knot > 0.0 { at / knot } else { 1.0 },
                    Some((knot, middle)) => middle + (to - middle) * (at - knot) / (1.0 - knot).max(1e-12),
                }
            };
            let mut more: Vec<f64> = knots.iter().flatten().map(|k| k.0).filter(|k| *k > 1e-6 && *k < 1.0 - 1e-6).collect();
            more.sort_by(f64::total_cmp);
            more.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            all.extend(more.iter().map(|k| (low + k * step, width(0, *k), width(1, *k))));
            all.push((heights[i], cuts[i], fills[i]));
        }
        let mut cut = Side { area: vec![0.0; all.len()], slope: all.iter().map(|w| -w.1).collect() };
        let mut fill = Side { area: vec![0.0; all.len()], slope: all.iter().map(|w| w.2).collect() };
        for i in 1..all.len() {
            fill.area[i] = fill.area[i - 1] + 0.5 * (all[i].0 - all[i - 1].0) * (all[i - 1].2 + all[i].2);
            let j = all.len() - 1 - i;
            cut.area[j] = cut.area[j + 1] + 0.5 * (all[j + 1].0 - all[j].0) * (all[j].1 + all[j + 1].1);
        }
        // Even the lowest road may have some fill, and the highest some cut.
        let (first, last) = (areas[0].1, areas[n - 1].0);
        fill.area.iter_mut().for_each(|a| *a += first);
        cut.area.iter_mut().for_each(|a| *a += last);
        Section { heights: all.iter().map(|a| a.0).collect(), cut, fill }
    }

    pub fn lowest(&self) -> f64 {
        self.heights[0]
    }

    pub fn highest(&self) -> f64 {
        self.heights[self.heights.len() - 1]
    }

    /// About where cut and fill are the same
    pub fn even(&self) -> f64 {
        let i = self.cut.area.iter().zip(&self.fill.area).position(|(cut, fill)| fill >= cut);
        self.heights[i.unwrap_or(self.heights.len() - 1)]
    }

    pub fn cut(&self, z: f64) -> Value {
        self.look(&self.cut, z)
    }

    pub fn fill(&self, z: f64) -> Value {
        self.look(&self.fill, z)
    }

    fn look(&self, side: &Side, z: f64) -> Value {
        let i = self.heights.partition_point(|h| *h <= z).clamp(1, self.heights.len() - 1) - 1;
        let over = z - self.heights[i];
        let bend = (side.slope[i + 1] - side.slope[i]) / (self.heights[i + 1] - self.heights[i]);
        Value { value: side.area[i] + over * (side.slope[i] + 0.5 * bend * over), slope: side.slope[i] + bend * over, bend }
    }

    /// What lies between two heights of the table each, from the lowest to the highest
    pub fn layers(&self) -> impl Iterator<Item = Layer> + '_ {
        (1..self.heights.len()).map(|i| {
            let thickness = self.heights[i] - self.heights[i - 1];
            let of = |side: &Side| (side.slope[i - 1], (side.slope[i] - side.slope[i - 1]) / thickness);
            Layer { thickness, cut: of(&self.cut), fill: of(&self.fill) }
        })
    }

    /// The least value of `cut * (area of the cut) + fill * (area of the fill) + tilt * z` for any height in the table. Each piece between
    /// two heights is a parabola, so looking at all of them gives the true minimum, whatever the signs are.
    pub fn least(&self, cut: f64, fill: f64, tilt: f64) -> f64 {
        let mut least = f64::INFINITY;
        for i in 0..self.cut.area.len() - 1 {
            let (low, step) = (self.heights[i], self.heights[i + 1] - self.heights[i]);
            let start = cut * self.cut.area[i] + fill * self.fill.area[i] + tilt * low;
            let slope = cut * self.cut.slope[i] + fill * self.fill.slope[i] + tilt;
            let bend = (cut * (self.cut.slope[i + 1] - self.cut.slope[i]) + fill * (self.fill.slope[i + 1] - self.fill.slope[i])) / step;
            let at = |over: f64| start + over * (slope + 0.5 * bend * over);
            least = least.min(at(0.0)).min(at(step));
            if bend > 0.0 && slope < 0.0 && -slope / bend < step {
                least = least.min(at(-slope / bend));
            }
        }
        least
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Level ground: a road 10 m wide, with slopes of 1 in 1.5
    pub fn level(ground: f64) -> Section {
        let heights: Vec<f64> = (0..=40).map(|i| ground - 40.0 + 2.0 * f64::from(i)).collect();
        let width = |h: f64| if h > 0.0 { 10.0 + 3.0 * h } else { 0.0 };
        let area = |h: f64| if h > 0.0 { 10.0 * h + 1.5 * h * h } else { 0.0 };
        let table = |f: &dyn Fn(f64) -> f64| -> Vec<(f64, f64)> { heights.iter().map(|z| (f(ground - z), f(z - ground))).collect() };
        Section::new(&heights, &table(&width), &table(&area))
    }

    #[test]
    fn areas_are_those_of_a_trapezium() {
        let section = level(100.0);
        for h in [2.0, 6.0, 10.0, 40.0] {
            let exact = 10.0 * h + 1.5 * h * h;
            assert!((section.fill(100.0 + h).value - exact).abs() < 1e-9 && (section.fill(100.0 + h).slope - 10.0 - 3.0 * h).abs() < 1e-9);
            assert!((section.cut(100.0 - h).value - exact).abs() < 1e-9 && (section.cut(100.0 - h).slope + 10.0 + 3.0 * h).abs() < 1e-9);
            assert_eq!(section.cut(100.0 + h).value, 0.0);
        }
        // In between, too, but for the first step, where the width jumps
        for h in [3.1, 7.7] {
            assert!((section.fill(100.0 + h).value - 10.0 * h - 1.5 * h * h).abs() < 0.2);
        }
    }

    #[test]
    fn slopes_are_those_of_the_areas() {
        let section = level(0.0);
        for z in [-12.3, -0.4, 0.7, 5.2] {
            for look in [Section::cut, Section::fill] {
                let (a, b) = (look(&section, z - 1e-4), look(&section, z + 1e-4));
                let here = look(&section, z);
                assert!((here.slope - (b.value - a.value) / 2e-4).abs() < 1e-5);
                assert!((here.bend - (b.slope - a.slope) / 2e-4).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn the_least_is_the_least() {
        let section = level(3.0);
        for (cut, fill, tilt) in [(5.0, 8.0, 0.0), (5.0, 8.0, 100.0), (5.0, 8.0, -300.0), (-1.0, 4.0, 2.0)] {
            let least = section.least(cut, fill, tilt);
            let tried = (0..=80_000)
                .map(|i| {
                    let z = section.lowest() + i as f64 * 1e-3;
                    cut * section.cut(z).value + fill * section.fill(z).value + tilt * z
                })
                .fold(f64::INFINITY, f64::min);
            assert!(least <= tried + 1e-9 && least > tried - 0.01, "{least} {tried}");
        }
    }
}
