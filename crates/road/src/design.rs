//! What a road for a certain speed has to be like. The numbers are those of the Washington State Department of Transportation's Design Manual
//! M 22-01.24 (November 2026), in its units: feet, miles per hour, and percent. Everything else in this program is in metres.

pub const FOOT: f64 = 0.3048;

struct Row {
    speed: u32,
    /// The smallest radius if curves are banked by up to 6 % and 8 % (exhibits 1250-6 and 1250-5), in feet
    radius: [f64; 2],
    /// The length over which the banking of a curve begins, for 6 % and 8 % (exhibit 1250-8), in feet. It is that for one lane of 12 feet. The
    /// manual asks for more where the edge is further from the middle, as in a widened curve; that is not counted here.
    runoff: [f64; 2],
    /// The steepest grade in mountains (exhibit 1220-2), in percent
    grade: f64,
}

const fn row(speed: u32, radius: [f64; 2], runoff: [f64; 2], grade: f64) -> Row {
    Row { speed, radius, runoff, grade }
}

const ROWS: [Row; 8] = [
    row(25, [145.0, 135.0], [105.0, 135.0], 10.0),
    row(30, [235.0, 215.0], [110.0, 145.0], 9.0),
    row(35, [345.0, 315.0], [115.0, 155.0], 8.0),
    row(40, [490.0, 450.0], [125.0, 165.0], 8.0),
    row(45, [645.0, 590.0], [135.0, 180.0], 7.0),
    row(50, [840.0, 760.0], [145.0, 190.0], 7.0),
    row(55, [1065.0, 965.0], [155.0, 205.0], 6.0),
    row(60, [1340.0, 1205.0], [160.0, 215.0], 6.0),
];

/// How wide a road with two lanes of 12 feet is in a curve, for long trucks (exhibit 1240-1): radius and width, in feet
const WIDTHS: [(f64, f64); 12] = [
    (3000.0, 24.0),
    (2000.0, 26.0),
    (1000.0, 27.0),
    (800.0, 28.0),
    (600.0, 29.0),
    (500.0, 30.0),
    (400.0, 31.0),
    (350.0, 32.0),
    (300.0, 33.0),
    (250.0, 35.0),
    (200.0, 37.0),
    (150.0, 41.0),
];

/// How far one must see to stop in time (1260.03), in feet: 2.5 seconds until the brakes work, then 11.2 feet per second squared.
/// `grade`: uphill is positive.
pub fn sight(speed: u32, grade: f64) -> f64 {
    let v = f64::from(speed);
    1.47 * v * 2.5 + v * v / (30.0 * (11.2 / 32.2 + grade))
}

/// The row for a speed in tables that go from 25 to 60 mph in steps of 5
pub fn of_speed(speed: u32) -> usize {
    speed.clamp(25, 60).div_ceil(5) as usize - 5
}

/// How much a curve must be banked by method 5 of AASHTO's Green Book, which the tables of most states follow. `radius` in metres, and `most`
/// and the result as ratios. Below 1.5 % a road with a crown is good enough, and up to 2 % both sides lean by 2 %.
pub fn method_5(speed: u32, radius: f64, most: f64) -> f64 {
    // The friction that is counted on, and how fast cars drive on average
    const EACH: [(f64, f64); 8] = [(0.23, 24.0), (0.20, 28.0), (0.18, 32.0), (0.16, 36.0), (0.15, 40.0), (0.14, 44.0), (0.13, 48.0), (0.12, 52.0)];
    let (friction, running) = EACH[of_speed(speed)];
    let v = f64::from(speed);
    let bend = FOOT / radius;
    let (sharpest, corner) = (15.0 * (most + friction) / (v * v), 15.0 * most / (running * running));
    let h = most * v * v / (running * running) - most;
    let (s1, s2) = (h / corner, (friction - h) / (sharpest - corner));
    let middle = corner * (sharpest - corner) * (s2 - s1) / (2.0 * sharpest);
    let by_friction = if bend <= corner {
        middle * (bend / corner).powi(2) + s1 * bend
    } else {
        middle * ((sharpest - bend) / (sharpest - corner)).powi(2) + h + s2 * (bend - corner)
    };
    (v * v * bend / 15.0 - by_friction).clamp(0.0, most)
}

/// The rules for one speed, in metres and as ratios
#[derive(Clone, Debug)]
pub struct Design {
    /// In miles per hour
    pub speed: u32,
    /// How much a curve is banked at most
    pub bank: f64,
    pub radius: f64,
    /// Each curve begins and ends with a spiral of this length, over which it is banked.
    pub spiral: f64,
    pub grade: f64,
    /// How far one must see to stop, driving down the steepest grade
    pub sight: f64,
    /// How much the slope may change in a metre, on a crest and in a sag
    pub crest: f64,
    pub sag: f64,
    /// Changes of grade are at least so long.
    pub shortest: f64,
    pub shape: Shape,
}

/// The road across
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub lane: f64,
    pub shoulder: f64,
    /// Beside the shoulder where the ground is higher
    pub ditch: f64,
    /// How many metres a slope goes sideways for each metre up or down
    pub cut: f64,
    pub fill: f64,
}

impl Design {
    /// `None` if the manual has nothing for this speed. `icy`: where there often is snow or ice, curves are banked by 6 % at most.
    pub fn new(speed: u32, icy: bool) -> Option<Design> {
        let row = ROWS.iter().find(|r| r.speed == speed)?;
        let which = usize::from(!icy);
        let grade = row.grade / 100.0;
        // For one of the directions each slope goes down, so that one is what counts. Rounded up as in the manual.
        let far = (sight(speed, -grade) / 5.0).ceil() * 5.0;
        let crest = (far * far / 2158.0).ceil();
        let sag = (far * far / (400.0 + 3.5 * far)).ceil();
        Some(Design {
            speed,
            bank: [0.06, 0.08][which],
            radius: row.radius[which] * FOOT,
            spiral: row.runoff[which] * FOOT,
            grade,
            sight: far * FOOT,
            crest: 0.01 / (crest * FOOT),
            sag: 0.01 / (sag * FOOT),
            shortest: (3.0 * f64::from(speed)).max(far) * FOOT,
            shape: Shape { lane: 12.0 * FOOT, shoulder: 4.0 * FOOT, ditch: 4.0 * FOOT, cut: 1.0, fill: 1.5 },
        })
    }

    /// The same with grades and curves in the profile that keep something in reserve
    pub fn gentler(&self, part: f64) -> Design {
        Design { grade: part * self.grade, crest: part * self.crest, sag: part * self.sag, ..self.clone() }
    }

    /// How much the road is banked where it is so curved. At the smallest radius this is the most that is allowed; in between it is the curve
    /// of the British Columbia supplement to the Canadian guide, which is close to the manual's tables and has no corners.
    pub fn banked(&self, curvature: f64) -> f64 {
        let v = f64::from(self.speed) * 1.609_344;
        let k = curvature.abs() * v * v;
        let full = v * v / self.radius;
        k / (127.0 + k * (1.0 / self.bank - 127.0 / full))
    }

    /// How much wider the road is in such a curve. It grows with the curvature, so all along the spiral, which can be faster than the taper that the
    /// manual asks for (1240.02(5)).
    pub fn wider(&self, curvature: f64) -> f64 {
        let k = curvature.abs() * FOOT; // for each foot
        let last = WIDTHS[WIDTHS.len() - 1];
        if k <= 0.0 {
            return 0.0;
        }
        let mut before = (0.0, 24.0);
        for (radius, width) in WIDTHS {
            if k <= 1.0 / radius {
                let part = (k - before.0) / (1.0 / radius - before.0);
                return (before.1 + part * (width - before.1) - 24.0) * FOOT;
            }
            before = (1.0 / radius, width);
        }
        (last.1 - 24.0) * FOOT * (k * last.0)
    }

    /// How long the lines of sight are that must be free, along the middle of the road. The lane inside a curve is a little shorter.
    pub fn watched(&self) -> f64 {
        self.sight / (1.0 - 0.5 * self.shape.lane / self.radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_5_gives_the_published_radii() {
        // Montana Exhibit 3-5 (8 %) and TxDOT table 4-7 (6 %): radius in feet and rate
        let published =
            [(40, 0.08, 2510.0, 0.03), (40, 0.08, 1310.0, 0.05), (40, 0.08, 720.0, 0.07), (60, 0.08, 3890.0, 0.04), (60, 0.08, 1820.0, 0.07)];
        for (speed, most, radius, rate) in published.into_iter().chain([(40, 0.06, 1440.0, 0.04), (40, 0.06, 5230.0, 0.015)]) {
            let e = method_5(speed, radius * FOOT, most);
            assert!((e - rate).abs() < 0.0003, "{speed} {radius}: {e}");
        }
    }

    #[test]
    fn sight_is_that_of_the_manual() {
        // Exhibit 1260-1, level, and exhibit 1260-2, 9 % down
        for (speed, level, down) in [(25, 155.0, 173.0), (30, 200.0, 227.0), (40, 305.0, 354.0), (50, 425.0, 507.0), (60, 570.0, 686.0)] {
            assert_eq!((sight(speed, 0.0) / 5.0).ceil() * 5.0, level);
            assert!((sight(speed, -0.09) - down).abs() < 1.0, "{speed}: {}", sight(speed, -0.09));
        }
    }

    #[test]
    fn curves_are_as_in_the_manual() {
        let d = Design::new(30, false).unwrap();
        assert!((d.banked(1.0 / d.radius) - 0.08).abs() < 1e-12 && d.banked(0.0) == 0.0);
        assert!((d.wider(1.0 / (300.0 * FOOT)) / FOOT - 9.0).abs() < 1e-9);
        assert!((d.wider(1.0 / (3000.0 * FOOT))).abs() < 1e-9);
    }

    #[test]
    fn there_is_a_design_for_every_speed_of_the_manual() {
        for speed in (25..=60).step_by(5) {
            let (dry, icy) = (Design::new(speed, false).unwrap(), Design::new(speed, true).unwrap());
            assert!(icy.radius > dry.radius && dry.shortest >= dry.sight && dry.crest > 0.0);
        }
        assert!(Design::new(20, false).is_none() && Design::new(33, false).is_none());
    }
}
