#!/usr/bin/env python3
"""Whether verify.py notices what is wrong: it gets roads in which something was changed, and has to refuse them.

    python3 tools/test_verify.py
"""

import array
import contextlib
import copy
import io
import json
import math
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest import mock

import verify
from verify import NS

ROOT = Path(__file__).parent.parent


def refused(of, *args):
    """What of all that is checked was not as it should be"""
    verify.check.failed, out = 0, io.StringIO()
    with contextlib.redirect_stdout(out):
        code = of(*args)
    wrong = [line.removeprefix("  NO ").strip() for line in out.getvalue().splitlines() if line.startswith("  NO ")]
    assert len(wrong) == verify.check.failed and code in (None, int(bool(wrong)))
    return wrong


class Hillside:
    """A straight road of 400 m along a hillside, as high as the ground in its middle"""

    LENGTH, STATIONS = 400.0, 81

    def __init__(self, folder, steep):
        self.site, self.folder, self.steep = folder / "site.json", folder, steep
        about = {"corner": [0.0, 0.0], "cell": 10.0, "columns": 61, "rows": 31, "lowest": 0.0, "unit": 0.01}
        self.site.write_text(json.dumps(about))
        raw = array.array("H", [round(1000 * steep * j) for j in range(31) for _ in range(61)])
        if sys.byteorder == "big":
            raw.byteswap()
        self.site.with_suffix(".bin").write_bytes(raw.tobytes())

    def height(self, y):
        return self.steep * y

    def ends(self):
        """Where the slopes end: uphill, and downhill"""
        edge, ditch = verify.LANE + verify.SHOULDER, verify.DITCH
        # Where there is no slope, the program puts its end a centimetre beside the road.
        return (edge + ditch) / (1 - self.steep), max(edge / verify.FILL / (1 / verify.FILL - self.steep), edge + 0.01)

    def said(self):
        """What the program would say of it, if it proved the bound with prices of nothing"""
        price = json.loads((ROOT / "results/spirit/road.json").read_text())["prices"]
        edge, (cut_to, fill_to) = verify.LANE + verify.SHOULDER, self.ends()
        cut, fill = self.steep * (edge + verify.DITCH) * cut_to / 2, self.steep * edge * fill_to / 2
        missing = fill - price["yields"] * cut
        earth = min(price["borrow"], price["cut"] / price["yields"]) if missing > 0 else -min(price["waste"], price["fill"])
        works = self.LENGTH * (price["cut"] * cut + price["fill"] * fill + earth * missing)
        n = self.STATIONS
        nothing = {"rise": [0.0] * (n - 1), "fall": [0.0] * (n - 1)} | {name: [0.0] * n for name in ("earth", "crest", "sag", "lowest", "highest")}
        return {
            "speed": 50,
            "icy": False,
            "prices": price,
            "cost": {"earthworks": works, "paving": price["paving"] * self.LENGTH},
            "findings": [
                {"what": "Radius of curves", "must": True, "kept": True},
                {"what": "Room to overtake", "must": False, "kept": False},
                {"what": "What a driver sees", "must": True, "kept": True},
                {"what": "Slopes of different legs", "must": True, "kept": True},
            ],
            "proof": {"bound": 1.0} | nothing,
        }

    def write(self, said):
        z, edge, (up, down) = self.height(150.0), verify.LANE + verify.SHOULDER, self.ends()
        across = [(up, self.height(150 + up)), (edge, z), (0.0, z), (-edge, z), (-down, self.height(150 - down))]
        n = self.STATIONS
        places = [(100 + self.LENGTH * i / (n - 1), *p) for i in range(n) for p in across]
        points = "".join(f'<P id="{i + 1}">{150 + off:.3f} {x:.3f} {high:.3f}</P>' for i, (x, off, high) in enumerate(places))
        faces = "".join(f"<F>{a} {a + 1} {a + 5}</F><F>{a + 1} {a + 6} {a + 5}</F>" for i in range(n - 1) for a in range(5 * i + 1, 5 * i + 5))
        line = f'<Line length="{self.LENGTH}" staStart="0"><Start>150 100</Start><End>150 {100 + self.LENGTH}</End></Line>'
        profile = f"<PVI>0 {z}</PVI><PVI>{self.LENGTH} {z}</PVI>"
        (self.folder / "road.xml").write_text(
            f'<LandXML xmlns="{NS[1:-1]}"><Alignments><Alignment length="{self.LENGTH}"><CoordGeom>{line}</CoordGeom>'
            f"<Profile><ProfAlign>{profile}</ProfAlign></Profile></Alignment></Alignments>"
            f"<Surfaces><Surface><Definition><Pnts>{points}</Pnts><Faces>{faces}</Faces></Definition></Surface></Surfaces></LandXML>"
        )
        (self.folder / "road.json").write_text(json.dumps(said))

    def refused(self, said):
        self.write(said)
        with mock.patch.object(sys, "argv", ["verify.py", str(self.site), str(self.folder)]):
            return refused(verify.main)

    def right(self):
        """The same with the bound that the checker finds"""
        said = self.said()
        [wrong] = self.refused(said)
        assert wrong.startswith("the bound: "), wrong
        said["proof"]["bound"] = float(wrong.split()[2].rstrip(",").replace(",", ""))
        return said


class Whole(unittest.TestCase):
    """The whole check, of a small road"""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.road = Hillside(Path(folder.name), 0.3)

    def test_a_good_road_passes(self):
        self.assertEqual(self.road.refused(self.road.right()), [])

    def test_a_rule_that_the_program_calls_broken(self):
        said = self.road.right()
        said["findings"][0]["kept"] = False
        self.assertEqual(self.road.refused(said), ["all rules that must hold are kept: Radius of curves"])

    def test_the_rules_that_only_the_program_checks(self):
        for name in ("What a driver sees", "Slopes of different legs"):
            lost, broken = f"the two that are not checked here are among them: {name}", f"all rules that must hold are kept: {name}"
            said = self.road.said()
            self.assertEqual(refused(verify.the_findings, said), [])
            [rule] = [f for f in said["findings"] if f["what"] == name]
            rule["kept"] = False
            self.assertEqual(refused(verify.the_findings, said), [broken])
            rule["must"] = False
            self.assertEqual(refused(verify.the_findings, said), [lost])
            said["findings"].remove(rule)
            self.assertEqual(refused(verify.the_findings, said), [lost])
        said = self.road.right()
        said["findings"] = []
        [wrong] = self.road.refused(said)
        self.assertEqual(wrong, "the two that are not checked here are among them: What a driver sees, Slopes of different legs")

    def test_stations_that_are_too_far_apart(self):
        said = self.road.right()
        said["proof"]["earth"] = said["proof"]["earth"][::2]
        self.assertEqual(self.road.refused(said), ["stations are at most 5 m apart: 41 of them"])

    def test_limits_that_only_the_file_knows(self):
        # "Station 60 has to lie 50 m lower than station 20", and each metre is worth 500 $.
        said = self.road.right()
        said["proof"]["pairs"] = [[20, 60, 0.0, -50.0, 500.0, 0.0]]
        self.assertEqual(self.road.refused(said), [])
        said["proof"]["bound"] += 20_000.0
        [wrong] = self.road.refused(said)
        self.assertTrue(wrong.startswith("the bound"), wrong)

    def test_costs_and_bounds_that_are_wrong(self):
        for part, name, what in (("cost", "earthworks", "the earthworks"), ("cost", "paving", "the paving"), ("proof", "bound", "the bound")):
            said = self.road.right()
            said[part][name] *= 1.02
            [wrong] = self.road.refused(said)
            self.assertTrue(wrong.startswith(what), wrong)


class Level(unittest.TestCase):
    """A road where there is nothing to dig, or next to nothing"""

    def refused(self, steep, change=lambda said: None):
        with tempfile.TemporaryDirectory() as folder:
            road = Hillside(Path(folder), steep)
            said = road.said()
            said["proof"]["bound"] = 0.0
            change(said)
            return road.refused(said)

    def test_it_passes(self):
        self.assertEqual(self.refused(0.0), [])
        # Half a dollar for each metre
        self.assertEqual(self.refused(0.001), [])

    def test_sums_that_are_wrong(self):
        def say(earthworks, bound):
            return lambda said: (said["cost"].update(earthworks=earthworks), said["proof"].update(bound=bound))

        above = "this road is not cheaper than the bound: it costs 0 $ more"
        self.assertEqual(self.refused(0.0, say(800.0, 0.0)), ["the earthworks: 0, said to be 800"])
        self.assertEqual(self.refused(0.0, say(0.0, 800.0)), ["the bound: 0, said to be 800", above])
        self.assertEqual(self.refused(0.0, say(0.0, 300.0)), [above])


class Slopes(unittest.TestCase):
    def test_they_may_go_as_far_as_the_rule_says(self):
        # Downhill, a fill begins at the edge of the road and gets closer to the ground by 1 / 1.5 - 0.6 m with every metre.
        with tempfile.TemporaryDirectory() as folder:
            hill = Hillside(Path(folder), 0.6)
            hill.write(hill.said())
            line = verify.Line(ET.parse(hill.folder / "road.xml").getroot().find(f"{NS}Alignments/{NS}Alignment"))
            section = verify.Section(verify.Ground(hill.site), line, verify.Rules(50, False), 200.0)
        highest = verify.REACH * (1 / verify.FILL - 0.6) - (verify.LANE + verify.SHOULDER) / verify.FILL
        self.assertAlmostEqual(section.within()[1] - section.middle, highest, delta=0.02)


class Drawing(unittest.TestCase):
    """What road.xml says besides the line and the profile, for the road past Spirit Lake"""

    @classmethod
    def setUpClass(cls):
        cls.root = ET.parse(ROOT / "results/spirit/road.xml").getroot()
        cls.ground = verify.Ground(ROOT / "sites/spirit.json")

    def refused(self, change=lambda alignment, surface: None):
        root = copy.deepcopy(self.root)
        alignment, surface = root.find(f"{NS}Alignments/{NS}Alignment"), root.find(f"{NS}Surfaces/{NS}Surface")
        change(alignment, surface)
        rules, line = verify.Rules(50, False), verify.Line(alignment)
        profile = verify.Profile(alignment.find(f"{NS}Profile/{NS}ProfAlign"))
        wrong = refused(verify.the_line, line, rules) + refused(verify.the_banking, alignment, line, rules)
        return [w.split(":")[0] for w in wrong + refused(verify.the_surface, surface, self.ground, line, profile, rules)]

    def test_as_it_is(self):
        self.assertEqual(self.refused(), [])

    def test_centres_corners_and_angles(self):
        def place(tag):
            return lambda alignment, _: setattr(alignment.find(f".//{NS}{tag}"), "text", "0.0 0.0")

        def angle(tag, name):
            return lambda alignment, _: alignment.find(f".//{NS}{tag}").set(name, "1.0")

        for change in (place("Center"), place("PI"), angle("Curve", "delta"), angle("Spiral", "theta")):
            self.assertEqual(self.refused(change), ["centres, corners and angles fit the curves"])

    def test_banking(self):
        def set_(tag, new):
            def change(alignment, _):
                e = alignment.find(f"{NS}Superelevation/{NS}{tag}")
                e.text = str(new(float(e.text)))

            return change

        inside, much = "to the inside, and as much as the formula says", "no curve is banked too much"
        self.assertEqual(self.refused(set_("FullSuperelev", lambda x: -x)), [inside])
        self.assertEqual(self.refused(set_("FullSuperelev", lambda x: 25.0)), [inside, "that is what AASHTO's method 5 asks for", much])
        self.assertEqual(self.refused(set_("FullSuperSta", lambda x: x - 20)), ["it begins and ends with the spirals"])
        self.assertEqual(self.refused(lambda a, _: a.remove(a.find(NS + "Superelevation")))[0], "every curve is banked")

    def test_surface(self):
        middle, slopes, steep = (
            "middle and edges are where line, profile and banking put them",
            "slopes end on the ground",
            "and are not steeper than they may be",
        )

        def move(which, by):
            def change(_, surface):
                e = surface.findall(f".//{NS}P")[which]
                e.text = " ".join(str(a + b) for a, b in zip(verify.numbers(e), by))

            return change

        def flat(_, surface):
            for e in surface.iter(NS + "P"):
                e.text = " ".join(e.text.split()[:2] + ["0.000"])

        def turn(_, surface):
            e = surface.find(f".//{NS}F")
            e.text = " ".join(reversed(e.text.split()))

        def leave_out(which):
            def change(_, surface):
                del surface.find(f".//{NS}Faces")[which]

            return change

        def only(which):
            """These stations, without triangles"""

            def change(_, surface):
                points, all_ = surface.find(f".//{NS}Pnts"), surface.findall(f".//{NS}P")
                points[:] = [p for i in range(len(all_) // 5)[which] for p in all_[5 * i : 5 * i + 5]]
                for i, p in enumerate(points):
                    p.set("id", str(i + 1))
                del surface.find(f".//{NS}Faces")[:]

            return change

        def add(text):
            return lambda _, surface: setattr(ET.SubElement(surface.find(f".//{NS}Faces"), NS + "F"), "text", text)

        def swap(_, surface):
            a, b = surface.findall(f".//{NS}P")[:2]
            a.attrib["id"], b.attrib["id"] = b.attrib["id"], a.attrib["id"]

        self.assertEqual(self.refused(flat), [middle, slopes, steep])
        self.assertEqual(self.refused(move(5 * 300 + 2, (0, 0, 0.1))), [middle])
        self.assertEqual(self.refused(move(5 * 300 + 1, (0, 0, 0.1))), [middle])
        self.assertEqual(self.refused(move(5 * 300, (0, 0, 0.1))), [slopes])
        self.assertEqual(self.refused(turn), ["no triangle is turned over"])
        stations = "five points for each station, in order, and stations at most 5 m apart"
        for change in (only(slice(0)), only(slice(None, None, 1303)), only(slice(None, None, 3)), swap):
            self.assertEqual(self.refused(change), [stations])
        triangles = "all others between the stations are there, and no more"
        for change in (only(slice(None)), leave_out(5000), add("1 2 6"), add("1 3 6")):
            self.assertEqual(self.refused(change), [triangles])

    def test_banking_follows_the_manual(self):
        # Montana's Exhibit 3-5: radius in feet and banking in percent
        for speed, feet, percent in ((40, 2510, 3), (40, 1310, 5), (40, 720, 7), (60, 3890, 4), (60, 1820, 7)):
            self.assertAlmostEqual(100 * verify.Rules(speed, False).method_5(1 / (feet * verify.FOOT)), percent, delta=0.03)
        rules = verify.Rules(50, False)
        self.assertEqual(rules.method_5(0.0), 0.0)
        self.assertTrue(math.isclose(rules.banked(1 / rules.radius), rules.bank))


if __name__ == "__main__":
    unittest.main()
