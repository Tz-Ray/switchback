//! What has to be dug away and filled up at one place, depending on how high the road is there.

/// Cut and fill areas across the road at one station, for every height of the road. Between the heights in the table the widths are taken
/// as changing evenly, so the areas are parabolas, without jumps in the slope.
#[derive(Clone, Debug)]
pub struct Section {
    /// The lowest height in the table, and the step to the next
    lowest: f64,
    step: f64,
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

impl Section {
    /// `widths`: for each height in the table, how wide the cut and the fill are there. Cuts get narrower as the road rises, fills wider.
    pub fn new(lowest: f64, step: f64, widths: &[(f64, f64)]) -> Section {
        assert!(widths.len() >= 2 && step > 0.0, "a table needs two heights");
        let mut cut = Side { area: vec![0.0; widths.len()], slope: widths.iter().map(|w| -w.0).collect() };
        let mut fill = Side { area: vec![0.0; widths.len()], slope: widths.iter().map(|w| w.1).collect() };
        for i in 1..widths.len() {
            fill.area[i] = fill.area[i - 1] + 0.5 * step * (widths[i - 1].1 + widths[i].1);
            let j = widths.len() - 1 - i;
            cut.area[j] = cut.area[j + 1] + 0.5 * step * (widths[j].0 + widths[j + 1].0);
        }
        Section { lowest, step, cut, fill }
    }

    pub fn lowest(&self) -> f64 {
        self.lowest
    }

    pub fn highest(&self) -> f64 {
        self.lowest + self.step * (self.cut.area.len() - 1) as f64
    }

    pub fn cut(&self, z: f64) -> Value {
        self.look(&self.cut, z)
    }

    pub fn fill(&self, z: f64) -> Value {
        self.look(&self.fill, z)
    }

    fn look(&self, side: &Side, z: f64) -> Value {
        let last = side.area.len() - 2;
        let i = (((z - self.lowest) / self.step).floor().max(0.0) as usize).min(last);
        let over = z - self.lowest - self.step * i as f64;
        let bend = (side.slope[i + 1] - side.slope[i]) / self.step;
        Value { value: side.area[i] + over * (side.slope[i] + 0.5 * bend * over), slope: side.slope[i] + bend * over, bend }
    }

    /// The least value of `cut * (area of the cut) + fill * (area of the fill) + tilt * z` for any height in the table. Each piece between
    /// two heights is a parabola, so looking at all of them gives the true minimum, whatever the signs are.
    pub fn least(&self, cut: f64, fill: f64, tilt: f64) -> f64 {
        let mut least = f64::INFINITY;
        for i in 0..self.cut.area.len() - 1 {
            let low = self.lowest + self.step * i as f64;
            let start = cut * self.cut.area[i] + fill * self.fill.area[i] + tilt * low;
            let slope = cut * self.cut.slope[i] + fill * self.fill.slope[i] + tilt;
            let bend = (cut * (self.cut.slope[i + 1] - self.cut.slope[i]) + fill * (self.fill.slope[i + 1] - self.fill.slope[i])) / self.step;
            let at = |over: f64| start + over * (slope + 0.5 * bend * over);
            least = least.min(at(0.0)).min(at(self.step));
            if bend > 0.0 && slope < 0.0 && -slope / bend < self.step {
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
        let widths: Vec<(f64, f64)> = (0..=80)
            .map(|i| {
                let h = i as f64 - 40.0;
                (if h < 0.0 { 10.0 - 3.0 * h } else { 0.0 }, if h > 0.0 { 10.0 + 3.0 * h } else { 0.0 })
            })
            .collect();
        Section::new(ground - 40.0, 1.0, &widths)
    }

    #[test]
    fn areas_are_those_of_a_trapezium() {
        let section = level(100.0);
        // The table goes from no width at 0 to all of it a step further, so half a step of the full width is missing.
        for h in [2.0, 2.5, 10.0] {
            let exact = 10.0 * h + 1.5 * h * h;
            assert!((section.fill(100.0 + h).value - exact + 5.0).abs() < 1.0, "{:?}", section.fill(100.0 + h));
            assert!((section.cut(100.0 - h).value - exact + 5.0).abs() < 1.0);
            assert_eq!(section.cut(100.0 + h).value, 0.0);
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
