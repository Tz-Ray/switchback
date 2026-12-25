//! Writes a road as LandXML 1.2, which programs for road design read. docs/research.md, section 3, says what they expect.

use crate::check::Finished;
use crate::plan::{Element, Point, Pose};
use std::fmt::Write;

pub struct About<'a> {
    pub name: &'a str,
    /// The number of the coordinate system in the EPSG register
    pub epsg: u32,
    /// As in 2026-12-31 and 23:59:59
    pub date: &'a str,
    pub time: &'a str,
}

/// Northing comes first.
fn place(p: Point) -> String {
    format!("{:.8} {:.8}", p.y, p.x)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn radius(curvature: f64) -> String {
    if curvature == 0.0 { "INF".into() } else { format!("{:.8}", 1.0 / curvature.abs()) }
}

/// Where the straight lines at both ends of a piece meet
fn corner(a: &Pose, b: &Pose) -> Point {
    let (u, v) = (Point::direction(a.angle), Point::direction(b.angle));
    let way = b.at - a.at;
    a.at + u * ((way.x * v.y - way.y * v.x) / (u.x * v.y - u.y * v.x))
}

fn element(out: &mut String, e: &Element, station: f64, a: &Pose, b: &Pose) -> std::fmt::Result {
    let (start, end, length) = (place(a.at), place(b.at), e.length);
    let turn = if e.from + e.to > 0.0 { "ccw" } else { "cw" };
    if e.from == 0.0 && e.to == 0.0 {
        writeln!(out, r#"        <Line length="{length:.8}" staStart="{station:.8}"><Start>{start}</Start><End>{end}</End></Line>"#)
    } else if e.from == e.to {
        let centre = place(a.at + Point::direction(a.angle).left() * (1.0 / e.from));
        let (radius, delta) = (radius(e.from), (length * e.from).abs().to_degrees());
        write!(
            out,
            r#"        <Curve rot="{turn}" crvType="arc" radius="{radius}" length="{length:.8}" delta="{delta:.10}" staStart="{station:.8}">"#
        )?;
        writeln!(out, "<Start>{start}</Start><Center>{centre}</Center><End>{end}</End></Curve>")
    } else {
        let (from, to, theta) = (radius(e.from), radius(e.to), e.turn(length).abs().to_degrees());
        write!(out, r#"        <Spiral spiType="clothoid" rot="{turn}" length="{length:.8}" radiusStart="{from}" radiusEnd="{to}" "#)?;
        write!(out, r#"theta="{theta:.10}" staStart="{station:.8}">"#)?;
        writeln!(out, "<Start>{start}</Start><PI>{}</PI><End>{end}</End></Spiral>", place(corner(a, b)))
    }
}

/// The banking of each curve: it begins on the straight line, where the outer lane is turned until it is level, and goes on over the spiral.
fn banking(out: &mut String, f: &Finished) -> std::fmt::Result {
    let (plan, design) = (&f.road.plan, &f.road.design);
    for (i, (from, to)) in plan.spans.iter().enumerate() {
        let k = plan.at(0.5 * (from + to)).curvature;
        let rate = design.banked(k);
        let spiral = design.spiral;
        // From a crown of 2 % to level, with the same pace; but only half of the straight line is there for it.
        let crown = spiral * 0.02 / rate;
        let before = if i == 0 { from - 0.0 } else { 0.5 * (from - plan.spans[i - 1].1) };
        let after = if i + 1 == plan.spans.len() { plan.length() - to } else { 0.5 * (plan.spans[i + 1].0 - to) };
        // Down to the right is positive.
        let percent = -100.0 * rate * k.signum();
        let (full, ends) = (from + spiral, to - spiral);
        writeln!(out, r#"      <Superelevation staStart="{full:.4}" staEnd="{ends:.4}">"#)?;
        write!(out, "        <BeginRunoutSta>{:.4}</BeginRunoutSta><BeginRunoffSta>{from:.4}</BeginRunoffSta>", from - crown.min(before))?;
        write!(out, "<FullSuperSta>{full:.4}</FullSuperSta><FullSuperelev>{percent:.3}</FullSuperelev><RunoffSta>{ends:.4}</RunoffSta>")?;
        write!(out, "<StartofRunoutSta>{to:.4}</StartofRunoutSta><EndofRunoutSta>{:.4}</EndofRunoutSta>", to + crown.min(after))?;
        writeln!(out, "<AdverseSE>non-adverse</AdverseSE>\n      </Superelevation>")?;
    }
    Ok(())
}

/// The finished road as triangles between the middle, the edges and the ends of the slopes at each station. Inside a sharp curve, a long slope
/// ends beyond the centre of the curve, where the next stations lie the other way round. Triangles that would be turned over are left out, and
/// whoever reads the file can tell which.
fn surface(out: &mut String, f: &Finished) -> std::fmt::Result {
    writeln!(out, r#"    <Surface name="finished" desc="middle and edges of the road, and where its slopes meet the ground">"#)?;
    writeln!(out, r#"      <Definition surfType="TIN">"#)?;
    writeln!(out, "        <Pnts>")?;
    // Rounded before anything is decided, so that the file says all of it
    let millimetres = |v: f64| (1000.0 * v).round() / 1000.0;
    let points: Vec<(Point, f64)> =
        (0..f.poses.len()).flat_map(|i| f.across(i)).map(|(p, z)| (Point { x: millimetres(p.x), y: millimetres(p.y) }, z)).collect();
    for (i, (p, height)) in points.iter().enumerate() {
        writeln!(out, r#"          <P id="{}">{:.3} {:.3} {height:.3}</P>"#, i + 1, p.y, p.x)?;
    }
    writeln!(out, "        </Pnts>\n        <Faces>")?;
    for i in 0..f.poses.len() - 1 {
        for j in 1..5 {
            // From the left to the right, and forward
            let (a, b) = (5 * i + j, 5 * i + j + 1);
            let mut faces = String::new();
            for face in [[a, b, a + 5], [b, b + 5, a + 5]] {
                let [p, q, r] = face.map(|k| points[k - 1].0);
                // Twice the area is a whole number of square millimetres. What is less than one is nothing but rounding.
                if (q - p).left().dot(r - p) > 5e-7 {
                    write!(faces, "<F>{} {} {}</F>", face[0], face[1], face[2])?;
                }
            }
            if !faces.is_empty() {
                writeln!(out, "          {faces}")?;
            }
        }
    }
    writeln!(out, "        </Faces>\n      </Definition>\n    </Surface>")
}

pub fn write(f: &Finished, about: &About) -> String {
    let mut out = String::new();
    all(&mut out, f, about).expect("a string takes everything");
    out
}

fn all(out: &mut String, f: &Finished, about: &About) -> std::fmt::Result {
    let (plan, grades) = (&f.road.plan, &f.road.grades);
    let name = escape(about.name);
    let schema = "http://www.landxml.org/schema/LandXML-1.2";
    writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#)?;
    write!(out, r#"<LandXML xmlns="{schema}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" "#)?;
    write!(out, r#"xsi:schemaLocation="{schema} {schema}/LandXML-1.2.xsd" version="1.2" date="{}" time="{}" "#, about.date, about.time)?;
    writeln!(out, r#"language="English" readOnly="false">"#)?;
    write!(out, r#"  <Units><Metric areaUnit="squareMeter" linearUnit="meter" volumeUnit="cubicMeter" temperatureUnit="celsius" "#)?;
    writeln!(out, r#"pressureUnit="milliBars" angularUnit="decimal degrees" directionUnit="decimal degrees"/></Units>"#)?;
    writeln!(out, r#"  <CoordinateSystem name="EPSG:{0}" epsgCode="{0}"/>"#, about.epsg)?;
    writeln!(out, r#"  <Project name="{name}"/>"#)?;
    writeln!(out, r#"  <Application name="switchback" version="{}"/>"#, env!("CARGO_PKG_VERSION"))?;
    writeln!(out, "  <Alignments>")?;
    writeln!(out, r#"    <Alignment name="{name}" length="{:.8}" staStart="0.00000000">"#, plan.length())?;
    writeln!(out, "      <CoordGeom>")?;
    for (i, e) in plan.elements.iter().enumerate() {
        element(out, e, plan.stations[i], &plan.poses[i], &plan.poses[i + 1])?;
    }
    writeln!(out, "      </CoordGeom>")?;
    writeln!(out, r#"      <Profile name="{name}">"#)?;
    write!(out, r#"        <ProfSurf name="ground"><PntList2D>"#)?;
    for (i, pose) in f.poses.iter().enumerate() {
        write!(out, "{}{:.4} {:.4}", if i > 0 { " " } else { "" }, i as f64 * f.step, f.terrain.height(pose.at))?;
    }
    writeln!(out, "</PntList2D></ProfSurf>")?;
    writeln!(out, r#"        <ProfAlign name="road">"#)?;
    writeln!(out, "          <PVI>0.00000000 {:.8}</PVI>", grades.start)?;
    let (mut at, mut z) = (0.0, grades.start);
    for (v, slope) in grades.vertices.iter().zip(&grades.slopes) {
        z += slope * (v.station - at);
        at = v.station;
        writeln!(out, r#"          <ParaCurve length="{:.8}">{at:.8} {z:.8}</ParaCurve>"#, v.length)?;
    }
    writeln!(out, "          <PVI>{:.8} {:.8}</PVI>", plan.length(), grades.height(grades.length))?;
    writeln!(out, "        </ProfAlign>\n      </Profile>")?;
    banking(out, f)?;
    writeln!(out, "    </Alignment>\n  </Alignments>\n  <Surfaces>")?;
    surface(out, f)?;
    writeln!(out, "  </Surfaces>\n</LandXML>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Road;
    use crate::design::Design;
    use crate::grades::{Grades, Vertex};
    use crate::plan::{Curve, Plan, point};
    use crate::terrain::Terrain;

    /// The numbers in the text between `<tag ...>` and `</tag>`, for each time that it occurs
    fn numbers(text: &str, tag: &str) -> Vec<Vec<f64>> {
        let begin = format!("<{tag}");
        let parts = text.split(&begin).skip(1);
        let inside = parts.filter_map(|p| p.split_once('>')?.1.split_once(&format!("</{tag}>")).map(|x| x.0.to_string()));
        inside.map(|t| t.split_whitespace().map(|n| n.parse().unwrap()).collect()).collect()
    }

    #[test]
    fn pieces_join_and_northing_comes_first() {
        let level = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |_| 50.0);
        let curves = [
            Curve { centre: point(400.0, 600.0), radius: 80.0, left: true, spiral: 41.148 },
            Curve { centre: point(500.0, 750.0), radius: 60.0, left: false, spiral: 41.148 },
        ];
        let plan = Plan::new(point(100.0, 500.0), &curves, point(900.0, 800.0)).unwrap();
        let length = plan.length();
        let grades = Grades { start: 50.0, length, slopes: vec![0.02, -0.01], vertices: vec![Vertex { station: 0.4 * length, length: 100.0 }] };
        let road = Road { design: Design::new(25, false).unwrap(), plan, grades };
        let text = write(&Finished::new(&road, &level), &About { name: "a & b", epsg: 26911, date: "2026-12-31", time: "00:00:00" });
        assert!(text.contains(r#"<Alignment name="a &amp; b""#));
        let (starts, ends) = (numbers(&text, "Start"), numbers(&text, "End"));
        assert_eq!(starts.len(), 9);
        assert_eq!(starts[0], [500.0, 100.0]);
        assert_eq!(ends[8], [800.0, 900.0]);
        assert_eq!(starts[1..], ends[..8]);
        for (centre, curve) in numbers(&text, "Center").iter().zip(curves) {
            assert!((centre[0] - curve.centre.y).abs() < 1e-7 && (centre[1] - curve.centre.x).abs() < 1e-7);
        }
        // Down to the left in a curve to the left, and down to the right in the other
        let rates = numbers(&text, "FullSuperelev");
        assert!(rates[0][0] < -4.0 && rates[1][0] > 4.0, "{rates:?}");
        let pvi = numbers(&text, "PVI");
        assert!((pvi[1][0] - length).abs() < 1e-7 && (pvi[1][1] - (50.0 + 0.02 * 0.4 * length - 0.01 * 0.6 * length)).abs() < 1e-7);
        assert!((numbers(&text, "ParaCurve")[0][1] - (50.0 + 0.02 * 0.4 * length)).abs() < 1e-7);
        // On level ground no triangle is missing.
        assert_eq!(turned_over(&text), 0);
        assert_eq!(numbers(&text, "F").len(), 8 * (numbers(&text, "P").len() / 5 - 1));
    }

    /// How many triangles do not go anticlockwise
    fn turned_over(text: &str) -> usize {
        let points = numbers(text, "P");
        let clockwise = |face: &Vec<f64>| {
            let [a, b, c] = [0, 1, 2].map(|i| &points[face[i] as usize - 1]);
            (b[1] - a[1]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[1] - a[1]) <= 0.0
        };
        numbers(text, "F").iter().filter(|f| clockwise(f)).count()
    }

    #[test]
    fn no_triangle_is_turned_over_inside_a_hairpin() {
        // Uphill on the inside: the cut goes on for more than the 41 m to the centre of the curve.
        let radius = 41.148;
        let hill = Terrain::new(point(0.0, 0.0), 10.0, 101, 101, |p| 50.0 + 0.45 * (p.x - 500.0).clamp(0.0, 40.0) + 0.02 * p.y);
        let curve = Curve { centre: point(500.0, 500.0), radius, left: false, spiral: 41.148 };
        let plan = Plan::new(point(900.0, 458.0), &[curve], point(900.0, 542.0)).unwrap();
        let (length, height) = (plan.length(), |p: Point| hill.height(p));
        let grades = Grades { start: height(point(500.0, 458.0)) - 34.0, length, slopes: vec![0.0], vertices: vec![] };
        let road = Road { design: Design::new(25, false).unwrap(), plan, grades };
        let f = Finished::new(&road, &hill);
        assert!(f.poses.iter().zip(&f.crosses).any(|(p, c)| p.curvature < -0.024 && c.reach[1] > radius + 5.0));
        let text = write(&f, &About { name: "hairpin", epsg: 26911, date: "2026-12-31", time: "00:00:00" });
        assert_eq!(turned_over(&text), 0);
        // All that are missing would be: with all eight between each station and the next, as many are turned over as there are missing.
        let every = (0..f.poses.len() - 1).flat_map(|i| (1..5).map(move |j| 5 * i + j)).flat_map(|a| [[a, a + 1, a + 5], [a + 1, a + 6, a + 5]]);
        let every: String = every.map(|[a, b, c]| format!("<F>{a} {b} {c}</F>")).collect();
        let points = &text[..text.find("<Faces>").unwrap()];
        let missing = 8 * (f.poses.len() - 1) - numbers(&text, "F").len();
        assert!(missing > 0);
        assert_eq!(turned_over(&format!("{points}{every}")), missing);
    }
}
