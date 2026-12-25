//! What has to be dug away and filled up at one place, depending on how high the road is there.

/// Cut and fill areas across the road at one station, for every height of the road. Between the heights in the table the widths are taken
/// as changing evenly, so the areas are parabolas. At the heights themselves, widths may jump, but only so that the areas stay convex.
#[derive(Clone, Debug)]
pub struct Section {
    /// The heights in the table, from the lowest to the highest
    heights: Vec<f64>,
    cut: Side,
    fill: Side,
    /// If the road is lower than the first or higher than the second, some slope does not reach the ground.
    pub within: (f64, f64),
}

/// An area at each height of the table, and its derivative at the bottom and at the top of each layer between two of them
#[derive(Clone, Debug)]
struct Side {
    area: Vec<f64>,
    slope: Vec<(f64, f64)>,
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

/// The greatest convex function that is nowhere above these values
fn envelope(heights: &[f64], values: &[f64]) -> Vec<f64> {
    let secant = |a: usize, b: usize| (values[b] - values[a]) / (heights[b] - heights[a]);
    let mut corners: Vec<usize> = Vec::with_capacity(heights.len());
    for i in 0..heights.len() {
        while let [.., a, b] = corners[..] {
            if secant(a, b) < secant(b, i) {
                break;
            }
            corners.pop();
        }
        corners.push(i);
    }
    let mut all = Vec::with_capacity(heights.len());
    for pair in corners.windows(2) {
        all.extend((pair[0]..pair[1]).map(|i| values[pair[0]] + secant(pair[0], pair[1]) * (heights[i] - heights[pair[0]])));
    }
    all.push(values[heights.len() - 1]);
    all
}

impl Section {
    /// For each height: how wide the cut and the fill are there, and their areas.
    ///
    /// On steep and uneven ground areas jump: a little higher, and the slope of a fill misses the ground and goes on far down the hill. A
    /// problem with jumps has no proof of what is best. So this is a convex function close to the true areas: at the heights of the table it never
    /// says more than what is true, and between them hardly ever.
    pub fn new(heights: &[f64], widths: &[(f64, f64)], areas: &[(f64, f64)]) -> Section {
        assert!(heights.len() >= 2 && heights.len() == widths.len() && widths.len() == areas.len(), "a table needs two heights");
        assert!(heights.is_sorted_by(|a, b| a < b), "from the lowest to the highest");
        let n = heights.len();
        let cut: Vec<f64> = envelope(heights, &areas.iter().map(|a| a.0).collect::<Vec<_>>());
        let fill: Vec<f64> = envelope(heights, &areas.iter().map(|a| a.1).collect::<Vec<_>>());
        // How fast an area grows lies between how fast it does so on average below and above.
        let growth = |area: &[f64], i: usize| (area[i] - area[i - 1]) / (heights[i] - heights[i - 1]);
        let within = |area: &[f64], i: usize, slope: f64| {
            let slope = if i > 0 { slope.max(growth(area, i)) } else { slope };
            if i + 1 < n { slope.min(growth(area, i + 1)) } else { slope }
        };
        let fills: Vec<f64> = (0..n).map(|i| within(&fill, i, widths[i].1).max(0.0)).collect();
        let cuts: Vec<f64> = (0..n).map(|i| (-within(&cut, i, -widths[i].0)).max(0.0)).collect();
        // The area between two heights says how the width changes in between: at first not at all and then evenly, or the other way round. One
        // more height where that changes, and the parabolas have the right areas at all heights of the table.
        let mut all = vec![heights[0]];
        // The widths at the bottom and at the top of each layer, for cut and fill
        let mut layers: Vec<[(f64, f64); 2]> = Vec::new();
        for i in 1..n {
            let (low, step) = (heights[i - 1], heights[i] - heights[i - 1]);
            // Where the width begins or stops to change, how wide it is there, and at both ends
            let ways = [(cuts[i - 1], cuts[i], cut[i - 1] - cut[i]), (fills[i - 1], fills[i], fill[i] - fill[i - 1])].map(|(from, to, area)| {
                // 0: as wide as at the beginning all the time; 1: as wide as at the end
                let part = if (to - from).abs() < 1e-9 { 0.0 } else { ((area / step - from) / (to - from)).clamp(0.0, 1.0) };
                if part < 0.5 { (1.0 - 2.0 * part, from, from, to) } else { (2.0 * (1.0 - part), to, from, to) }
            });
            let mut ends: Vec<f64> = ways.iter().map(|w| w.0).filter(|k| *k > 1e-6 && *k < 1.0 - 1e-6).chain([1.0]).collect();
            ends.sort_by(f64::total_cmp);
            ends.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            let mut begin = 0.0;
            for end in ends {
                layers.push(ways.map(|(knot, middle, from, to)| {
                    let width = |at: f64| {
                        if 0.5 * (begin + end) < knot {
                            from + (middle - from) * (at / knot).min(1.0)
                        } else {
                            middle + (to - middle) * ((at - knot) / (1.0 - knot)).max(0.0)
                        }
                    };
                    (width(begin), width(end))
                }));
                all.push(low + end * step);
                begin = end;
            }
        }
        let count = all.len();
        // Even the lowest road may have some fill, and the highest some cut.
        let (first, last) = (fill[0], cut[n - 1]);
        let mut cut = Side { area: vec![last; count], slope: layers.iter().map(|l| (-l[0].0, -l[0].1)).collect() };
        let mut fill = Side { area: vec![first; count], slope: layers.iter().map(|l| l[1]).collect() };
        for i in 1..count {
            fill.area[i] = fill.area[i - 1] + 0.5 * (all[i] - all[i - 1]) * (fill.slope[i - 1].0 + fill.slope[i - 1].1);
            let j = count - 1 - i;
            cut.area[j] = cut.area[j + 1] - 0.5 * (all[j + 1] - all[j]) * (cut.slope[j].0 + cut.slope[j].1);
        }
        Section { heights: all, cut, fill, within: (f64::NEG_INFINITY, f64::INFINITY) }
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
        let (from, to) = side.slope[i];
        let bend = (to - from) / (self.heights[i + 1] - self.heights[i]);
        Value { value: side.area[i] + over * (from + 0.5 * bend * over), slope: from + bend * over, bend }
    }

    /// What lies between two heights of the table each, from the lowest to the highest
    pub fn layers(&self) -> impl Iterator<Item = Layer> + '_ {
        (1..self.heights.len()).map(|i| {
            let thickness = self.heights[i] - self.heights[i - 1];
            let of = |side: &Side| (side.slope[i - 1].0, (side.slope[i - 1].1 - side.slope[i - 1].0) / thickness);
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
            let ((a, b), (c, d)) = (self.cut.slope[i], self.fill.slope[i]);
            let slope = cut * a + fill * c + tilt;
            let bend = (cut * (b - a) + fill * (d - c)) / step;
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
    fn a_jump_is_never_overstated_and_nothing_is_lost_behind_it() {
        // From 2 metres on, the fill misses the ground and goes on to the valley.
        let heights: Vec<f64> = (-10..=10).map(f64::from).collect();
        let fill = |h: f64| if h <= 0.0 { 0.0 } else { 10.0 * h + h * h + if h >= 2.0 { 300.0 } else { 0.0 } };
        let width = |h: f64| if h <= 0.0 { 0.0 } else { 10.0 + 2.0 * h };
        let areas: Vec<(f64, f64)> = heights.iter().map(|h| (fill(-h), fill(*h))).collect();
        let widths: Vec<(f64, f64)> = heights.iter().map(|h| (width(-h), width(*h))).collect();
        let section = Section::new(&heights, &widths, &areas);
        for (z, (cut, fill)) in heights.iter().zip(&areas) {
            assert!(section.cut(*z).value <= cut + 1e-9 && section.fill(*z).value <= fill + 1e-9);
        }
        assert!((section.fill(10.0).value - areas[20].1).abs() < 1e-9 && (section.cut(-10.0).value - areas[0].0).abs() < 1e-9);
        // It is convex.
        let slopes: Vec<f64> = (0..200).map(|i| section.fill(-10.0 + 0.1 * f64::from(i)).slope).collect();
        assert!(slopes.is_sorted_by(|a, b| *a <= b + 1e-9));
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
