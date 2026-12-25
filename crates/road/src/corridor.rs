//! The road with its slopes in the ground: how wide it is, and how much has to be moved.

use crate::design::Design;
use crate::plan::{Plan, Point, Pose};
use crate::section::Section;
use crate::terrain::Terrain;

/// So many metres to each side the ground is looked at. Slopes have to reach it within that; for a road that is not finished yet, a little earlier.
pub const REACH: usize = 60;
const EARLIER: usize = 57;
const SPACING: f64 = 1.0;
/// Where a slope ends. On uneven ground it may just miss a bump, and then go on far down the hill. So if a road moves by a hand's breadth, its
/// earthworks can jump.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ends {
    /// Where it reaches the ground
    Exactly,
    /// It fades out while it goes the first metre into the ground. That needs a little more earth but changes evenly, which is needed to find out
    /// where a road should move.
    Gradually,
}

/// The heights in the table of a section, above and below the ground in the middle. Most roads stay close to it.
const HEIGHTS: [f64; 11] = [0.0, 0.6, 1.3, 2.2, 3.5, 5.5, 8.5, 13.0, 21.0, 40.0, 100.0];

/// Jumps of an area by less than this many square metres are not worth a height in the table, and heights are so many metres apart.
const SMALL: f64 = 0.3;
const APART: f64 = 0.03;

/// One half of the road and of its slopes, measured from the middle outwards
#[derive(Clone, Copy, Debug)]
pub struct Side {
    /// Where the ground may begin
    pub edge: f64,
    /// How much higher than the middle the road is there; in between it rises evenly.
    pub rise: f64,
    /// Up to here nothing may be higher than what a driver can look over.
    pub clear: f64,
}

impl Side {
    /// The left and the right side
    pub fn both(design: &Design, pose: &Pose) -> [Side; 2] {
        let curvature = pose.curvature;
        let (bank, wider) = (design.banked(curvature), design.wider(curvature));
        let edge = design.shape.lane + design.shape.shoulder;
        [1.0, -1.0].map(|sign| {
            // Drivers look from the middle of their lane.
            let clear = if sign * pose.view > 0.05 { 0.5 * design.shape.lane + sign * pose.view } else { 0.0 };
            if sign * curvature > 0.0 {
                Side { edge: edge + wider, rise: -bank * (edge + wider), clear }
            } else {
                Side { edge, rise: bank * edge, clear }
            }
        })
    }

    /// The lowest and the highest that the finished ground may be at an offset, seen from the middle of the road. On the road these are the
    /// same. Beside it, ground that is lower gets a fill, ground that is higher a cut, and what is in between stays as it is.
    pub fn allowed(&self, design: &Design, offset: f64) -> (f64, f64) {
        let beyond = offset - self.edge;
        if beyond <= 0.0 {
            let surface = self.rise * offset / self.edge;
            return (surface, surface);
        }
        let slope = |from: f64| (offset - from).max(0.0) / design.shape.cut;
        // What hides nothing is as high as the lane inside, which lies lower than the middle, and no higher: over a crest that is just gentle enough,
        // the line from the eyes of a driver to something of 2 feet passes hardly above the road.
        let over = self.rise * 0.5 * design.shape.lane / self.edge;
        let highest = (self.rise + slope(self.edge + design.shape.ditch)).min(over + slope(self.clear));
        (self.rise - beyond / design.shape.fill, highest.max(self.rise))
    }

    /// Where the slopes begin on their way up. What is higher than allowed before that has to go in any case.
    fn begins(&self, design: &Design) -> f64 {
        self.clear.max(self.edge + design.shape.ditch)
    }
}

/// What a side of the road needs at one place, looked at only as far as somebody asks. A road at height z needs a cut where z is below the
/// first number, and a fill where z is above the second.
struct Half<'a> {
    terrain: &'a Terrain,
    design: &'a Design,
    pose: Pose,
    out: Point,
    /// Positive if the side is inside a curve: what is outside is longer than what is inside.
    curvature: f64,
    side: Side,
    /// From here on, a slope that has reached the ground ends.
    begins: f64,
    ends: Ends,
    needs: Vec<(f64, f64)>,
}

impl Half<'_> {
    fn needs(&mut self, i: usize) -> (f64, f64) {
        while self.needs.len() <= i {
            let offset = self.needs.len() as f64 * SPACING;
            let ground = self.terrain.height(self.pose.at + self.out * offset);
            let (lowest, highest) = self.side.allowed(self.design, offset);
            self.needs.push((ground - highest, ground - lowest));
        }
        self.needs[i]
    }

    /// Between these heights both slopes reach the ground within so many metres.
    fn within(&mut self, reach: usize) -> (f64, f64) {
        // Where slopes begin, exactly, so that nothing jumps if a road gets a little wider
        let (begins, edge) = (self.begins, self.side.edge);
        let mut between = |offset: f64| {
            let offset = offset.min(reach as f64 - 1e-9);
            let (i, part) = (offset as usize, offset.fract());
            let (a, b) = (self.needs(i), self.needs(i + 1));
            (a.0 + part * (b.0 - a.0), a.1 + part * (b.1 - a.1))
        };
        let mut within = (between(begins).0, between(edge).1);
        for i in 0..=reach {
            let (offset, needs) = (i as f64 * SPACING, self.needs(i));
            // A cut ends where the ground is no longer too high, and a fill where it is no longer too low.
            if offset >= self.begins {
                within.0 = within.0.min(needs.0);
            }
            if offset >= self.side.edge {
                within.1 = within.1.max(needs.1);
            }
        }
        within
    }

    /// The heights at which a slope only just reaches the ground, and by how much its area jumps if the road gets a little lower (for a cut) or
    /// higher (for a fill). Small jumps are left out.
    fn jumps(&mut self, all: &mut Vec<(f64, f64)>) {
        self.needs(REACH);
        for (from, sign) in [(self.begins, -1.0), (self.side.edge, 1.0)] {
            // Seen as a fill: how high the road may be for its slope to end at each place
            let ends: Vec<f64> = self.needs.iter().map(|n| if sign > 0.0 { n.1 } else { -n.0 }).collect();
            let mut i = (from / SPACING).ceil() as usize;
            while i < REACH {
                let next = (i + 1..=REACH).find(|j| ends[*j] > ends[i]).unwrap_or(REACH);
                let area: f64 = ends[i..next].iter().map(|e| (ends[i] - e) * SPACING).sum();
                if area > SMALL {
                    all.push((sign * ends[i], area));
                }
                i = next;
            }
        }
    }

    /// Adds what a road at this height needs on this side to widths and areas, and says how far it reaches, and whether a slope is still open there.
    fn add(&mut self, z: f64, cross: &mut Cross) -> (f64, bool) {
        /// The part of a strip where something that changes evenly from `a` to `b` is above 0: its width and its area
        fn above(a: f64, b: f64) -> (f64, f64) {
            if a > 0.0 && b > 0.0 {
                (1.0, 0.5 * (a + b))
            } else if a <= 0.0 && b <= 0.0 {
                (0.0, 0.0)
            } else {
                let high = a.max(b);
                let part = high / (a - b).abs();
                (part, 0.5 * part * high)
            }
        }
        let mut reach = self.side.edge;
        let mut last = self.needs(0);
        // How much of the slopes is left
        let (mut cutting, mut filling) = (1.0, 1.0);
        let ends = self.ends;
        let left = |deep: f64| if ends == Ends::Gradually { (1.0 - deep).clamp(0.0, 1.0) } else { f64::from(u8::from(deep < 0.0)) };
        for i in 1..=REACH {
            let next = self.needs(i);
            let offset = i as f64 * SPACING;
            let weight = (1.0 - self.curvature * (offset - 0.5 * SPACING)).max(0.0) * SPACING;
            let mut far: f64 = 0.0;
            if cutting > 0.0 {
                let (width, area) = above(last.0 - z, next.0 - z);
                cross.widths.0 += cutting * weight * width;
                cross.areas.0 += cutting * weight * area;
                far = width;
                if offset >= self.begins {
                    cutting = left(z - next.0).min(cutting);
                }
            }
            if filling > 0.0 {
                let (width, area) = above(z - last.1, z - next.1);
                cross.widths.1 += filling * weight * width;
                cross.areas.1 += filling * weight * area;
                far = far.max(width);
                if offset >= self.side.edge {
                    filling = left(next.1 - z).min(filling);
                }
            }
            if far > 0.0 {
                reach = reach.max(offset - SPACING * (1.0 - far));
            }
            if cutting == 0.0 && filling == 0.0 {
                break;
            }
            last = next;
        }
        (reach, cutting > 0.0 || filling > 0.0)
    }
}

/// The road at one place, with both sides
struct Across<'a> {
    middle: f64,
    halves: [Half<'a>; 2],
}

impl Across<'_> {
    fn new<'a>(terrain: &'a Terrain, design: &'a Design, pose: &Pose, ends: Ends) -> Across<'a> {
        let left = Point::direction(pose.angle).left();
        let [a, b] = Side::both(design, pose);
        let half = |sign: f64, side: Side| Half {
            terrain,
            design,
            pose: *pose,
            out: left * sign,
            curvature: sign * pose.curvature,
            begins: side.begins(design),
            ends,
            side,
            needs: Vec::with_capacity(REACH + 1),
        };
        Across { middle: terrain.height(pose.at), halves: [half(1.0, a), half(-1.0, b)] }
    }

    fn cross(&mut self, z: f64) -> Cross {
        let mut cross = Cross::default();
        let sides = [0, 1].map(|i| self.halves[i].add(z, &mut cross));
        (cross.reach, cross.open) = (sides.map(|s| s.0), sides.map(|s| s.1));
        cross
    }

    /// Between these heights all slopes reach the ground within so many metres. If there are none, the one in the middle is the least bad.
    fn within(&mut self, reach: usize) -> (f64, f64) {
        let [a, b] = [0, 1].map(|i| self.halves[i].within(reach));
        let (low, high) = (a.0.max(b.0), a.1.min(b.1));
        if low <= high { (low, high) } else { (0.5 * (low + high), 0.5 * (low + high)) }
    }

    /// A table with these heights, and with those just before the jumps that lie between them
    fn table(&mut self, mut heights: Vec<f64>) -> Section {
        if self.halves[0].ends == Ends::Exactly {
            let (lowest, highest) = (heights[0], heights[heights.len() - 1]);
            let mut jumps = Vec::new();
            self.halves.iter_mut().for_each(|h| h.jumps(&mut jumps));
            jumps.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut kept: Vec<f64> = Vec::new();
            for (z, _) in jumps {
                if z > lowest + APART && z < highest - APART && kept.iter().all(|k| (k - z).abs() > APART) {
                    kept.push(z);
                }
            }
            heights.retain(|h| kept.iter().all(|k| (k - h).abs() > APART));
            heights.extend(kept);
            heights.sort_by(f64::total_cmp);
        }
        let crosses: Vec<Cross> = heights.iter().map(|z| self.cross(*z)).collect();
        let of = |f: fn(&Cross) -> (f64, f64)| -> Vec<(f64, f64)> { crosses.iter().map(f).collect() };
        let mut section = Section::new(&heights, &of(|c| c.widths), &of(|c| c.areas));
        section.within = self.within(EARLIER);
        section
    }

    fn section(&mut self) -> Section {
        let middle = self.middle;
        let below = HEIGHTS.iter().skip(1).rev().map(|h| middle - h);
        self.table(below.chain(HEIGHTS.iter().map(|h| middle + h)).collect())
    }
}

/// What the road does to the ground at one place, first of the cut and then of the fill
#[derive(Clone, Copy, Debug, Default)]
pub struct Cross {
    pub widths: (f64, f64),
    pub areas: (f64, f64),
    /// How far the slopes go to the left and to the right
    pub reach: [f64; 2],
    /// Whether one of them has not reached the ground by the end of what is looked at
    pub open: [bool; 2],
}

/// Places of equal distance along a road
pub fn stations(plan: &Plan, count: usize, design: &Design) -> Vec<Pose> {
    (0..count).map(|i| plan.watched(plan.length() * i as f64 / (count - 1) as f64, design.watched())).collect()
}

/// What digging and filling takes at one station, for all heights
pub fn section(terrain: &Terrain, design: &Design, pose: &Pose, ends: Ends) -> Section {
    Across::new(terrain, design, pose, ends).section()
}

/// The same, but only for heights that are at most `by` above or below `z`, and all the closer to the truth
pub fn section_around(terrain: &Terrain, design: &Design, pose: &Pose, z: f64, by: f64) -> Section {
    let heights = (-4..=4).map(|i| z + by * f64::from(i) / 4.0).collect();
    Across::new(terrain, design, pose, Ends::Exactly).table(heights)
}

/// What digging and filling takes at each station, for all heights
pub fn sections(terrain: &Terrain, design: &Design, poses: &[Pose], ends: Ends) -> Vec<Section> {
    poses.iter().map(|pose| section(terrain, design, pose, ends)).collect()
}

/// Between which heights all slopes reach the ground as the check wants it. `Section::within` is a little narrower: that is for planning.
pub fn reaching(terrain: &Terrain, design: &Design, pose: &Pose) -> (f64, f64) {
    Across::new(terrain, design, pose, Ends::Exactly).within(REACH)
}

/// What the road does at one height, straight from the ground
pub fn cross(terrain: &Terrain, design: &Design, pose: &Pose, z: f64) -> Cross {
    Across::new(terrain, design, pose, Ends::Exactly).cross(z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Curve, point};

    fn design() -> Design {
        let mut d = Design::new(30, false).unwrap();
        (d.shape.lane, d.shape.shoulder, d.shape.ditch, d.shape.cut, d.shape.fill) = (4.0, 1.0, 1.0, 1.0, 2.0);
        d
    }

    fn straight() -> Vec<Pose> {
        stations(&Plan::new(point(100.0, 500.0), &[], point(900.0, 500.0)).unwrap(), 21, &design())
    }

    #[test]
    fn areas_on_level_ground() {
        let level = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |_| 50.0);
        // Cut: 12 m wide at the bottom, slopes 1:1, 4 m deep. Fill: 10 m wide on top, slopes 2:1, 3 m high.
        for (z, cut, fill) in [(46.0, 12.0 * 4.0 + 16.0, 0.0), (50.0, 0.0, 0.0), (53.0, 0.0, 10.0 * 3.0 + 18.0)] {
            let c = cross(&level, &design(), &straight()[3], z);
            assert!((c.areas.0 - cut).abs() < 1.0 && (c.areas.1 - fill).abs() < 1.0, "{c:?}");
            assert!((c.reach[0] - (if z < 50.0 { 5.0 + 1.0 + 50.0 - z } else { 5.0 + 2.0 * (z - 50.0) })).abs() < 0.2);
        }
    }

    #[test]
    fn a_hillside_is_cut_above_and_filled_below() {
        let hill = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |p| 0.3 * p.y);
        let c = cross(&hill, &design(), &straight()[3], 150.0);
        assert!(c.areas.0 > 3.0 && c.areas.1 > 3.0, "{c:?}");
    }

    #[test]
    fn tables_agree_with_the_ground() {
        let hill = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |p| 0.25 * p.y + 4.0 * (p.x * 0.03).sin() * (p.y * 0.05).cos());
        let design = design();
        let poses = straight();
        let tables = sections(&hill, &design, &poses, Ends::Exactly);
        for lift in [-12.0, -5.0, -1.0, 0.0, 0.5, 4.0, 9.0] {
            for (pose, table) in poses.iter().zip(&tables) {
                let z = hill.height(pose.at) + lift;
                let (cut, fill) = cross(&hill, &design, pose, z).areas;
                let off = (table.cut(z).value - cut).abs().max((table.fill(z).value - fill).abs());
                assert!(off < 0.3 + 0.01 * (cut + fill), "{lift}: {off} of {cut} {fill}");
            }
        }
    }

    #[test]
    fn the_table_hardly_ever_says_more_than_is_true() {
        let hill = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |p| 0.5 * p.y + 1.5 * (p.y * 0.13).sin() + 1.5 * (p.x * 0.11).cos());
        let design = design();
        let (mut more, mut less): (f64, f64) = (0.0, 0.0);
        for i in 0..40 {
            let pose = Pose { at: point(260.0 + 7.0 * f64::from(i), 500.0 - 3.0 * f64::from(i)), ..straight()[3] };
            let section = section(&hill, &design, &pose, Ends::Exactly);
            for k in -160..160 {
                let z = hill.height(pose.at) + 0.05 * f64::from(k);
                let areas = cross(&hill, &design, &pose, z).areas;
                for off in [section.cut(z).value - areas.0, section.fill(z).value - areas.1] {
                    more = more.max(off);
                    less = less.max(-off);
                }
            }
        }
        println!("the table says up to {more:.2} more and {less:.2} less");
        // Between the heights of the table it is an estimate, but a close one.
        assert!(more < 1.5 && less > 20.0);
    }

    #[test]
    fn earthworks_change_evenly_if_slopes_end_gradually() {
        // A hillside as steep as a fill, with bumps that a slope may just miss
        let hill = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |p| 0.5 * p.y + 1.5 * (p.y * 0.13).sin() + 1.5 * (p.x * 0.11).cos());
        let design = design();
        let jump = |ends: Ends| {
            let fill = |by: f64| {
                let pose = Pose { at: point(260.0 + by, 500.0 + by), ..straight()[3] };
                let z = hill.height(point(260.0, 500.0)) + 1.0;
                if ends == Ends::Exactly { cross(&hill, &design, &pose, z).areas.1 } else { section(&hill, &design, &pose, ends).fill(z).value }
            };
            let all: Vec<f64> = (0..400).map(|i| fill(0.05 * f64::from(i))).collect();
            all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max)
        };
        println!("jumps by {:.1} and by {:.1}", jump(Ends::Exactly), jump(Ends::Gradually));
        assert!(jump(Ends::Gradually) < 0.4 * jump(Ends::Exactly));
    }

    #[test]
    fn slopes_reach_the_ground_only_between_some_heights() {
        // A hillside that is steeper than a fill can be, and flat ground
        for (steep, name) in [(0.6, "hill"), (0.0, "level")] {
            let hill = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |p| steep * p.y + 2.0 * (p.y * 0.1).sin());
            let design = design();
            let pose = straight()[3];
            let (low, high) = section(&hill, &design, &pose, Ends::Exactly).within;
            let ground = hill.height(pose.at);
            assert!(low < high, "{name}: {low} {high}");
            assert!(if steep > 0.0 { high < ground + 1.0 } else { high > ground + 20.0 && low < ground - 40.0 }, "{name}: {low} {ground} {high}");
            for (z, good) in [(low + 0.1, true), (low - 0.1, false), (high - 0.1, true), (high + 0.1, false)] {
                let reach = cross(&hill, &design, &pose, z).reach;
                assert_eq!(reach[0].max(reach[1]) <= EARLIER as f64, good, "{name} at {z}: {reach:?}");
            }
            // The check allows more where the ground goes on evenly, 1.5 m for a slope of 2:1, and nowhere less.
            let (lowest, highest) = reaching(&hill, &design, &pose);
            assert!(lowest <= low && highest >= if steep > 0.0 { high } else { high + 1.0 }, "{name}: {lowest} {low} {high} {highest}");
            for (z, open) in [(lowest + 1e-6, false), (lowest - 1e-6, true), (highest - 1e-6, false), (highest + 1e-6, true)] {
                assert_eq!(cross(&hill, &design, &pose, z).open.contains(&true), open, "{name} at {z}");
            }
        }
    }

    #[test]
    fn curves_need_more_room_inside() {
        // A road around a hill, cut into the inside and filled on the outside
        let cone = Terrain::new(point(0.0, 0.0), 5.0, 201, 201, |p| 200.0 - 0.3 * (p - point(500.0, 500.0)).length());
        let curve = Curve { centre: point(500.0, 500.0), radius: 70.0, left: true, spiral: 0.0 };
        let plan = Plan::new(point(100.0, 430.0), &[curve], point(100.0, 570.0)).unwrap();
        let pose = plan.watched(plan.length() / 2.0, design().watched());
        assert!((pose.curvature - 1.0 / 70.0).abs() < 1e-9);
        let z = cone.height(pose.at) - 1.0;
        let (bent, same) = (cross(&cone, &design(), &pose, z), cross(&cone, &design(), &Pose { curvature: 0.0, view: 0.0, ..pose }, z));
        assert!(bent.areas.0 > same.areas.0 && bent.reach[0] > same.reach[0] + 2.0, "{bent:?} {same:?}");
        // Up to where a driver has to see, nothing is higher than 2 feet above the edge of the road.
        let [left, right] = Side::both(&design(), &pose);
        assert!(left.clear > 3.0 && left.rise < 0.0 && right.rise > 0.0, "{left:?} {right:?}");
        for offset in 0..left.clear as usize {
            assert!(left.allowed(&design(), offset as f64).1 <= 0.0);
        }
    }
}
