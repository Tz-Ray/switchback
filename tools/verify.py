#!/usr/bin/env python3
"""Checks a road that switchback has written, without any of its code.

    python3 tools/verify.py sites/rattlesnake.json results/rattlesnake

Reads the line, its banking, the profile and the finished surface from road.xml as another program would, goes along them by numerical
integration, digs the road into the ground itself, and works out what that costs. Then it takes the prices in road.json and proves with them
that no other profile on this line, within the rules, costs less than the bound. It knows the rules itself: road.json only says for which
speed the road is and whether there often is ice.

It does not check what a driver sees, nor whether slopes of different legs overlap. For these two it only insists that road.json has them
among the rules that must hold, and kept. Needs nothing but Python.
"""

import argparse
import array
import heapq
import json
import math
import sys
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path

FOOT = 0.3048
NS = "{http://www.landxml.org/schema/LandXML-1.2}"

# Radius (6 %, 8 %), length of the runoff (6 %, 8 %) in feet and grade in percent for each speed: WSDOT Design Manual, exhibits 1250-6, 1250-5,
# 1250-8 and 1220-2
SPEEDS = {
    25: (145, 135, 105, 135, 10),
    30: (235, 215, 110, 145, 9),
    35: (345, 315, 115, 155, 8),
    40: (490, 450, 125, 165, 8),
    45: (645, 590, 135, 180, 7),
    50: (840, 760, 145, 190, 7),
    55: (1065, 965, 155, 205, 6),
    60: (1340, 1205, 160, 215, 6),
}
# Exhibit 1240-1: how wide two lanes are in a curve, in feet
WIDTHS = [(3000, 24), (2000, 26), (1000, 27), (800, 28), (600, 29), (500, 30), (400, 31), (350, 32), (300, 33), (250, 35), (200, 37), (150, 41)]

# AASHTO's method 5: the friction that is counted on, and how fast cars drive on average
EACH = {25: (0.23, 24), 30: (0.20, 28), 35: (0.18, 32), 40: (0.16, 36), 45: (0.15, 40), 50: (0.14, 44), 55: (0.13, 48), 60: (0.12, 52)}

LANE, SHOULDER, DITCH, CUT, FILL = 12 * FOOT, 4 * FOOT, 4 * FOOT, 1.0, 1.5
# So many metres beside the road, slopes have to have reached the ground.
REACH = 60
# Stations may be so many metres apart.
SPACING = 5
# Rules that only the program itself looks at
UNSEEN = ("What a driver sees", "Slopes of different legs")


class Failure(Exception):
    pass


def check(good, what, detail=""):
    print(f"  {'ok ' if good else 'NO '} {what}{': ' + detail if detail else ''}")
    if not good:
        check.failed += 1


check.failed = 0


def numbers(element):
    return [float(x) for x in element.text.split()]


class Ground:
    def __init__(self, path):
        site = json.loads(path.read_text())
        self.x, self.y = site["corner"]
        self.cell, self.columns, self.rows = site["cell"], site["columns"], site["rows"]
        raw = array.array("H", path.with_suffix(".bin").read_bytes())
        if sys.byteorder == "big":
            raw.byteswap()
        self.heights = [site["lowest"] + site["unit"] * h for h in raw]

    def height(self, x, y):
        a, b = (x - self.x) / self.cell, (y - self.y) / self.cell
        i, j = min(max(int(a), 0), self.columns - 2), min(max(int(b), 0), self.rows - 2)
        a, b = a - i, b - j
        k = j * self.columns + i
        h = self.heights
        return (h[k] * (1 - a) + h[k + 1] * a) * (1 - b) + (h[k + self.columns] * (1 - a) + h[k + self.columns + 1] * a) * b


class Line:
    """The line as LandXML has it: pieces with a start, a length and a curvature at both ends"""

    def __init__(self, alignment):
        self.pieces = []
        self.length = float(alignment.get("length"))
        for e in alignment.find(NS + "CoordGeom"):
            kind = e.tag.removeprefix(NS)
            y, x = map(float, e.find(NS + "Start").text.split())
            end_y, end_x = map(float, e.find(NS + "End").text.split())
            sign = {"cw": -1, "ccw": 1, None: 0}[e.get("rot")]
            curvature = lambda name: 0.0 if e.get(name) == "INF" else sign / float(e.get(name))
            k = {
                "Line": lambda: (0.0, 0.0),
                "Curve": lambda: (curvature("radius"),) * 2,
                "Spiral": lambda: (curvature("radiusStart"), curvature("radiusEnd")),
            }[kind]()
            self.pieces.append({"kind": kind, "at": (x, y), "end": (end_x, end_y), "length": float(e.get("length")), "k": k, "from": float(e.get("staStart")), "xml": e})
        # The first piece is straight and shows the way. All other angles follow from the curvature.
        first = self.pieces[0]
        angle = math.atan2(first["end"][1] - first["at"][1], first["end"][0] - first["at"][0])
        for p in self.pieces:
            p["angle"] = angle
            angle += p["length"] * (p["k"][0] + p["k"][1]) / 2

    def within(self, p, s):
        """Place, angle and curvature after s metres of a piece, by Simpson's rule"""
        a, b = p["k"]
        slope = (b - a) / p["length"]
        turn = lambda t: p["angle"] + a * t + slope * t * t / 2
        x, y = p["at"]
        if a == b == 0:
            return x + s * math.cos(p["angle"]), y + s * math.sin(p["angle"]), p["angle"], 0.0
        n = 2 * max(2, math.ceil(abs(s) / 4))
        h = s / n
        weights = [1 if i in (0, n) else 4 if i % 2 else 2 for i in range(n + 1)]
        x += h / 3 * sum(w * math.cos(turn(i * h)) for i, w in enumerate(weights))
        y += h / 3 * sum(w * math.sin(turn(i * h)) for i, w in enumerate(weights))
        return x, y, turn(s), a + slope * s

    def at(self, station):
        station = min(max(station, 0.0), self.length)
        p = next((p for p in reversed(self.pieces) if p["from"] <= station), self.pieces[0])
        return self.within(p, station - p["from"])


class Profile:
    def __init__(self, element):
        points = [(e.tag.removeprefix(NS), *map(float, e.text.split()), float(e.get("length", 0))) for e in element]
        self.points = points
        self.slopes = [(b[2] - a[2]) / (b[1] - a[1]) for a, b in zip(points, points[1:])]

    def height(self, station):
        z = self.points[0][2] + self.slopes[0] * (station - self.points[0][1])
        for (_, at, _, length), before, after in zip(self.points[1:-1], self.slopes, self.slopes[1:]):
            into = station - at + length / 2
            if into > 0:
                z += (after - before) * (into * into / (2 * length) if into < length else station - at)
        return z


class Rules:
    def __init__(self, speed, icy):
        row = SPEEDS[speed]
        self.speed = speed
        self.bank = 0.06 if icy else 0.08
        self.radius, self.runoff = row[0 if icy else 1] * FOOT, row[2 if icy else 3] * FOOT
        self.grade = row[4] / 100
        sight = 1.47 * speed * 2.5 + speed**2 / (30 * (11.2 / 32.2 - self.grade))
        sight = 5 * math.ceil(sight / 5)
        self.sight = sight * FOOT
        self.crest = 0.01 / (math.ceil(sight**2 / 2158) * FOOT)
        self.sag = 0.01 / (math.ceil(sight**2 / (400 + 3.5 * sight)) * FOOT)
        self.shortest = max(3 * speed, sight) * FOOT

    def banked(self, k):
        v2 = (self.speed * 1.609344) ** 2
        return v2 * abs(k) / (127 + v2 * abs(k) * (1 / self.bank - 127 * self.radius / v2))

    def method_5(self, k):
        """How much a curve must be banked"""
        friction, running = EACH[self.speed]
        v2, bend = self.speed**2, FOOT * abs(k)
        sharpest, corner = 15 * (self.bank + friction) / v2, 15 * self.bank / running**2
        h = self.bank * v2 / running**2 - self.bank
        s1, s2 = h / corner, (friction - h) / (sharpest - corner)
        middle = corner * (sharpest - corner) * (s2 - s1) / (2 * sharpest)
        if bend <= corner:
            by_friction = middle * (bend / corner) ** 2 + s1 * bend
        else:
            by_friction = middle * ((sharpest - bend) / (sharpest - corner)) ** 2 + h + s2 * (bend - corner)
        return min(max(v2 * bend / 15 - by_friction, 0.0), self.bank)

    def wider(self, k):
        k = abs(k) * FOOT
        if k == 0:
            return 0.0
        before = (0.0, 24.0)
        for radius, width in WIDTHS:
            if k <= 1 / radius:
                return (before[1] + (k - before[0]) / (1 / radius - before[0]) * (width - before[1]) - 24) * FOOT
            before = (1 / radius, width)
        return 17 * FOOT * k * 150

    def side(self, k, sign):
        """How far the road goes to one side, and how much higher than the middle it is there"""
        inside = sign * k > 0
        edge = LANE + SHOULDER + (self.wider(k) if inside else 0)
        return edge, self.banked(k) * edge * (-1 if inside else 1)


class Section:
    """The ground across the road at one station, and what a road at some height does to it"""

    STEP = 0.5

    def __init__(self, ground, line, rules, station):
        x, y, angle, k = line.at(station)
        left = (-math.sin(angle), math.cos(angle))
        self.middle = ground.height(x, y)
        self.k = k
        view = self.view(line, rules, station, x, y, angle)
        self.sides = []
        for sign in (1, -1):
            edge, rise = rules.side(k, sign)
            clear = LANE / 2 + sign * view if sign * view > 0.05 else 0.0
            over = rise * LANE / 2 / edge
            strips = []
            for i in range(round(REACH / self.STEP) + 1):
                offset = i * self.STEP
                g = ground.height(x + sign * offset * left[0], y + sign * offset * left[1])
                if offset <= edge:
                    low = high = rise * offset / edge
                else:
                    low = rise - (offset - edge) / FILL
                    high = max(rise, min(rise + max(offset - edge - DITCH, 0) / CUT, over + max(offset - clear, 0) / CUT))
                strips.append((g - high, g - low))
            self.sides.append((sign, edge, max(clear, edge + DITCH), strips))

    def view(self, line, rules, station, x, y, angle):
        """How far beside the road the lines of sight pass that must be free"""
        sight = rules.sight / (1 - LANE / 2 / rules.radius)
        c, s = math.cos(angle), math.sin(angle)
        most = 0.0
        for behind in (0.3, 0.5, 0.7):
            (ax, ay, *_), (bx, by, *_) = line.at(station - behind * sight), line.at(station + (1 - behind) * sight)
            a, b = (ax - x) * c + (ay - y) * s, (bx - x) * c + (by - y) * s
            part = a / (a - b) if a < 0 < b else 0.5
            px, py = ax + (bx - ax) * part - x, ay + (by - ay) * part - y
            past = -px * s + py * c
            if abs(past) > abs(most):
                most = past
        return most

    def within(self):
        """Below the first height a cut does not reach the ground, and above the second a fill does not. The rule says that the ground is looked at
        every metre, and where the slope begins, between two of these places."""
        low, high = -math.inf, math.inf
        for _, edge, begins, strips in self.sides:
            metres = strips[:: round(1 / self.STEP)]

            def there(offset, which):
                i = min(int(offset), REACH - 1)
                return metres[i][which] + min(offset - i, 1) * (metres[i + 1][which] - metres[i][which])

            low = max(low, min([there(begins, 0)] + [m[0] for offset, m in enumerate(metres) if offset >= begins]))
            high = min(high, max([there(edge, 1)] + [m[1] for offset, m in enumerate(metres) if offset >= edge]))
        return (low, high) if low <= high else ((low + high) / 2,) * 2

    def areas(self, z):
        cut = fill = 0.0
        for sign, edge, begins, strips in self.sides:
            for which in (0, 1):
                area = 0.0
                last = strips[0][which] - z if which == 0 else z - strips[0][which]
                for i in range(1, len(strips)):
                    now = strips[i][which] - z if which == 0 else z - strips[i][which]
                    offset = i * self.STEP
                    if last > 0 or now > 0:
                        mean = (last + now) / 2 if last > 0 and now > 0 else max(last, now) ** 2 / (2 * abs(last - now))
                        area += mean * self.STEP * max(0.0, 1 - sign * self.k * (offset - self.STEP / 2))
                    if now <= 0 and offset >= (begins if which == 0 else edge):
                        break
                    last = now
                if which == 0:
                    cut += area
                else:
                    fill += area
        return cut, fill


def least(section, cut, fill, tilt, share, low, high):
    """No height between `low` and `high` gives less than this for `share * (cut * its cut + fill * its fill) + tilt * height`, and one gives
    hardly more.

    On real ground areas jump, so nothing smooth or convex is taken for granted. But the higher the road, the smaller the cut and the larger the
    fill. So between two heights it cannot be less than with the cut of the upper and the fill of the lower one. Whatever range could be the
    lowest is divided until nothing is left to gain."""
    known = {}

    def areas(z):
        if z not in known:
            known[z] = section.areas(z)
        return known[z]

    def value(z):
        c, f = areas(z)
        return share * (cut * c + fill * f) + tilt * z

    def under(a, b):
        return share * (cut * areas(b)[0] + fill * areas(a)[1]) + min(tilt * a, tilt * b)

    best = min(value(low), value(high))
    ranges = [(under(low, high), low, high)]
    while True:
        lowest, a, b = heapq.heappop(ranges)
        if best - lowest <= 0.5 + 1e-5 * abs(best) or b - a < 1e-3:
            return lowest
        middle = (a + b) / 2
        best = min(best, value(middle))
        heapq.heappush(ranges, (under(a, middle), a, middle))
        heapq.heappush(ranges, (under(middle, b), middle, b))


def carrying(need, low, high, by):
    """What it costs at least to bring and to take earth: the greatest value of all prices that rise and fall by no more than `by` from one
    station to the next. The best prices lie on two ladders, one from the lowest and one from the highest price, so it is enough to try those."""
    steps = int((high - low) / by) + 1
    prices = sorted({low + i * by for i in range(steps + 1) if low + i * by <= high} | {high - i * by for i in range(steps + 1) if high - i * by >= low})
    n = len(prices)
    reach, j = [], 0
    for p in prices:
        while prices[j] < p - by - 1e-9:
            j += 1
        reach.append(j)
    best = [0.0] * n
    for amount in need:
        # The best over all prices close enough: those within `by` are few on each ladder.
        new = []
        for i, p in enumerate(prices):
            k, most = reach[i], -math.inf
            while k < n and prices[k] <= p + by + 1e-9:
                most = max(most, best[k])
                k += 1
            new.append(most + amount * p)
        best = new
    return max(best)


def the_line(line, rules):
    print("The line, from road.xml")
    away = 0.0
    for p, q in zip(line.pieces, line.pieces[1:] + [None]):
        x, y, *_ = line.within(p, p["length"])
        away = max(away, math.dist((x, y), p["end"]), math.dist(p["end"], q["at"]) if q else 0)
    check(away < 1e-4, "each piece ends where it says and the next one begins there", f"{away * 1000:.4f} mm off at most")
    total = sum(p["length"] for p in line.pieces)
    check(abs(total - line.length) < 1e-5, "the lengths add up", f"{total:.3f} m")
    jumps = max((abs(p["k"][1] - q["k"][0]) for p, q in zip(line.pieces, line.pieces[1:])), default=0)
    check(jumps < 1e-12, "the curvature never jumps")
    radius = min((1 / abs(p["k"][0]) for p in line.pieces if p["kind"] == "Curve"), default=math.inf)
    check(radius >= rules.radius - 1e-6, "no curve is too sharp", f"{radius:.1f} m, at least {rules.radius:.1f}")
    spirals = [p["length"] for p in line.pieces if p["kind"] == "Spiral"]
    check(min(spirals, default=math.inf) >= rules.runoff - 1e-6, "banking has room to begin", f"{min(spirals, default=0):.1f} m, at least {rules.runoff:.1f}")
    # What programs draw a curve from: its centre, where the straight lines at its ends meet, and by how much it turns
    off = turned = 0.0
    for p in line.pieces:
        (x, y), k, xml = p["at"], p["k"], p["xml"]
        turn = p["length"] * (k[0] + k[1]) / 2
        if p["kind"] == "Curve":
            cy, cx = numbers(xml.find(NS + "Center"))
            off = max(off, math.dist((cx, cy), (x - math.sin(p["angle"]) / k[0], y + math.cos(p["angle"]) / k[0])))
            turned = max(turned, abs(float(xml.get("delta")) - math.degrees(abs(turn))))
        elif p["kind"] == "Spiral":
            py, px = numbers(xml.find(NS + "PI"))
            for (ax, ay), angle in ((p["at"], p["angle"]), (p["end"], p["angle"] + turn)):
                off = max(off, abs((px - ax) * math.sin(angle) - (py - ay) * math.cos(angle)))
            turned = max(turned, abs(float(xml.get("theta")) - math.degrees(abs(turn))))
    check(off < 1e-4 and turned < 1e-5, "centres, corners and angles fit the curves", f"{off * 1000:.4f} mm and {turned:.7f} degrees off at most")


def the_banking(alignment, line, rules):
    print("The banking, from road.xml")
    bends = [p for p in line.pieces if p["kind"] == "Curve"]
    all_ = alignment.findall(NS + "Superelevation")
    check(len(all_) == len(bends), "every curve is banked", f"{len(all_)} of {len(bends)}")
    off = wrong = most = away = before = 0.0
    for p, xml in zip(bends, all_):
        value = {e.tag.removeprefix(NS): e.text for e in xml}
        rate, k = float(value["FullSuperelev"]) / 100, p["k"][0]
        # Down to the right is positive.
        off = max(off, abs(rate + math.copysign(rules.banked(k), k)))
        wrong, most = max(wrong, abs(abs(rate) - rules.method_5(k))), max(most, abs(rate))
        i = line.pieces.index(p)
        begins, ends = line.pieces[i - 1]["from"], line.pieces[i + 1]["from"] + line.pieces[i + 1]["length"]
        full = p["from"], p["from"] + p["length"]
        names = ("BeginRunoffSta", "FullSuperSta", "RunoffSta", "StartofRunoutSta")
        away = max([away] + [abs(float(value[name]) - at) for name, at in zip(names, (begins, *full, ends))])
        # The straight line between two curves belongs to only one of them at a time.
        first, last = float(value["BeginRunoutSta"]), float(value["EndofRunoutSta"])
        away = max(away, before - first, first - begins, ends - last)
        before = last
    away = max(away, before - line.length)
    check(off < 1e-5, "to the inside, and as much as the formula says", f"{100 * off:.4f} % off at most")
    check(wrong < 0.005, "that is what AASHTO's method 5 asks for", f"{100 * wrong:.2f} % off at most")
    check(most <= rules.bank + 1e-5, "no curve is banked too much", f"{100 * most:.1f} %, at most {100 * rules.bank:.0f}")
    check(away < 1e-3, "it begins and ends with the spirals")


def the_profile(ground, line, profile, rules):
    print("The profile, from road.xml")
    steepest = max(map(abs, profile.slopes))
    check(steepest <= rules.grade + 1e-7, "no grade is too steep", f"{100 * steepest:.2f} %, at most {100 * rules.grade:.0f}")
    curves = list(zip(profile.points[1:-1], profile.slopes, profile.slopes[1:]))
    sharpest = max((max((b - a) / rules.sag, (a - b) / rules.crest) / c[3] for c, a, b in curves), default=0)
    check(sharpest <= 1 + 1e-6, "no crest and no sag is too sharp", f"{100 * sharpest:.1f} % of what is allowed")
    shortest = min((c[3] for c, *_ in curves), default=math.inf)
    check(shortest >= rules.shortest - 1e-5, "no curve is too short", f"{shortest:.1f} m, at least {rules.shortest:.1f}")
    gaps = [b[1] - a[1] - (a[3] + b[3]) / 2 for a, b in zip(profile.points, profile.points[1:])]
    check(min(gaps) >= -1e-5, "none overlap")
    ends = [abs(profile.height(s) - ground.height(*line.at(s)[:2])) for s in (0.0, line.length)]
    check(max(ends) < 1e-3, "both ends meet the ground")


def the_surface(surface, ground, line, profile, rules):
    """Five points for each station, from the left to the right: where the slope ends, edge, middle, edge, and the other slope"""
    print("The finished surface, from road.xml")
    points = [numbers(p) for p in surface.iter(NS + "P")]
    n = len(points) // 5
    in_order = [p.get("id") for p in surface.iter(NS + "P")] == [str(i + 1) for i in range(5 * n)]
    enough = in_order and SPACING * (n - 1) >= line.length
    check(enough, f"five points for each station, in order, and stations at most {SPACING} m apart", f"{len(points)}")
    if not enough:
        return  # Nobody knows where they belong.
    road = lost = steep = far = 0.0
    for i in range(n):
        s = line.length * i / (n - 1)
        x, y, angle, k = line.at(s)
        left, z = (-math.sin(angle), math.cos(angle)), profile.height(s)
        toe_left, edge_left, middle, edge_right, toe_right = points[5 * i : 5 * i + 5]
        road = max(road, math.dist(middle, (y, x, z)))
        for sign, edge, toe in ((1, edge_left, toe_left), (-1, edge_right, toe_right)):
            wide, rise = rules.side(k, sign)
            road = max(road, math.dist(edge, (y + sign * wide * left[1], x + sign * wide * left[0], z + rise)))
            # The end of a slope lies straight beside the road and on the ground.
            away = sign * ((toe[1] - x) * left[0] + (toe[0] - y) * left[1])
            aside = (toe[1] - x) * left[1] - (toe[0] - y) * left[0]
            far = max(far, away)
            lost = max(lost, abs(aside), abs(toe[2] - ground.height(toe[1], toe[0])), wide - away)
            steep = max(steep, z + rise - (away - wide) / FILL - toe[2], toe[2] - (z + rise + max(away - wide - DITCH, 0) / CUT))
    check(road < 0.002, "middle and edges are where line, profile and banking put them", f"{1000 * road:.1f} mm off at most")
    check(lost < 0.01, "slopes end on the ground", f"{1000 * lost:.1f} mm off at most")
    # The program goes sideways by metres and in straight lines, also over the place in between where a slope begins.
    check(steep < 0.3, "and are not steeper than they may be", f"{100 * steep:.0f} cm off at most")
    check(far < REACH, "and not too far away", f"{far:.1f} m, at most {REACH}")

    def over(face):
        (ay, ax, _), (by, bx, _), (cy, cx, _) = (points[i] for i in face)
        # Places are whole millimetres. So twice the area is at least 1e-6 square metres, or nothing but rounding.
        return (bx - ax) * (cy - ay) - (by - ay) * (cx - ax) < 5e-7

    faces = [tuple(int(i) - 1 for i in face.text.split()) for face in surface.iter(NS + "F")]
    turned = sum(map(over, faces))
    check(turned == 0, "no triangle is turned over", f"{turned}")
    # Four strips lead from each station to the next, of two triangles each. Only those that would be turned over may be left out.
    strips = [5 * i + j for i in range(n - 1) for j in range(4)]
    asked = Counter(frozenset(f) for a in strips for f in ((a, a + 1, a + 5), (a + 1, a + 6, a + 5)) if not over(f))
    there = Counter(map(frozenset, faces))
    missing, needless = (sum(c.values()) for c in (asked - there, there - asked))
    check(missing == needless == 0, "all others between the stations are there, and no more", f"{missing} missing, {needless} too many")


def the_findings(said):
    print("What the program says itself, in road.json")
    broken = [f["what"] for f in said["findings"] if f["must"] and not f["kept"]]
    check(not broken, "all rules that must hold are kept", ", ".join(broken))
    lost = [name for name in UNSEEN if [f["must"] for f in said["findings"] if f["what"] == name] != [True]]
    check(not lost, "the two that are not checked here are among them", ", ".join(lost))


def agree(sum_, told, part, length):
    """Whether two sums are the same but for such a part. Where there is next to nothing to dig, a part of it says nothing. So they may always be
    a dollar apart for each metre of road. On made-up gentle ground it was up to 70 cents."""
    return abs(sum_ - told) <= max(part * told, length)


def the_costs(said, ground, line, profile, rules):
    print("What it costs")
    price, proof = said["prices"], said["proof"]
    n = len(proof["earth"])
    enough = SPACING * (n - 1) >= line.length
    check(enough, f"stations are at most {SPACING} m apart", f"{n} of them")
    if not enough:
        return
    step = line.length / (n - 1)
    share = [step / 2 if i in (0, n - 1) else step for i in range(n)]
    sections = [Section(ground, line, rules, i * step) for i in range(n)]
    heights = [profile.height(i * step) for i in range(n)]
    areas = [s.areas(z) for s, z in zip(sections, heights)]
    # Nobody pays more to be rid of earth than for spreading it, nor more to get it than for digging it.
    low, high = -min(price["waste"], price["fill"]), min(price["borrow"], price["cut"] / price["yields"])
    dig = sum(w * (price["cut"] * c + price["fill"] * f) for w, (c, f) in zip(share, areas))
    haul = carrying([w * (f - price["yields"] * c) for w, (c, f) in zip(share, areas)], low, high, price["haul"] * step)
    cost, told = dig + haul, said["cost"]["earthworks"]
    # The program looks at the ground every metre and this every half metre. Looking every 12 cm changes the sum by 0.8 %, because whether a
    # slope just catches a bump or runs on down the hill may depend on that.
    check(agree(cost, told, 0.01, line.length), "the earthworks", f"{cost:,.0f}, said to be {told:,.0f}")
    paving = price["paving"] * line.length
    check(abs(paving / said["cost"]["paving"] - 1) < 1e-6, "the paving", f"{paving:,.0f}")

    print("The proof that no other profile on this line is much cheaper")
    earth = [min(max(e, low), high) for e in proof["earth"]]
    for i in range(1, n):
        earth[i] = min(max(earth[i], earth[i - 1] - price["haul"] * step), earth[i - 1] + price["haul"] * step)
    # The prices of the rules pull each station up or down. What they allow is taken off once and for all.
    pull, sum_ = [0.0] * n, 0.0
    for i, (up, down) in enumerate(zip(proof["rise"], proof["fall"])):
        up, down = max(up, 0.0), max(down, 0.0)
        pull[i + 1] += up - down
        pull[i] -= up - down
        sum_ -= step * rules.grade * (up + down)
    for i in range(1, n - 1):
        crest, sag = max(proof["crest"][i], 0.0), max(proof["sag"][i], 0.0)
        for j, factor in ((i - 1, 1), (i, -2), (i + 1, 1)):
            pull[j] += factor * (sag - crest)
        sum_ -= step * step * (crest * rules.crest + sag * rules.sag)
    for i, s in enumerate(sections):
        lowest, highest = max(proof["lowest"][i], 0.0), max(proof["highest"][i], 0.0)
        if lowest or highest:
            low_, high_ = s.within()
            pull[i] += highest - lowest
            sum_ += (lowest * low_ if lowest else 0) - (highest * high_ if highest else 0)
        of_cut, of_fill = price["cut"] - earth[i] * price["yields"], price["fill"] + earth[i]
        if i in (0, n - 1):
            c, f = areas[i]
            sum_ += share[i] * (of_cut * c + of_fill * f) + pull[i] * heights[i]
        else:
            sum_ += least(s, of_cut, of_fill, pull[i], share[i], s.middle - 100, s.middle + 100)
    sum_ = max(sum_, 0.0)  # Earthworks never cost less than nothing.
    check(agree(sum_, proof["bound"], 0.004, line.length), "the bound", f"{sum_:,.0f}, said to be {proof['bound']:,.0f}")
    more = f"{100 * (cost / sum_ - 1):.2f} %" if sum_ > line.length else f"{cost - sum_:,.0f} $"
    # Neither by what was worked out here, nor by what the file says. A cent is rounding.
    check(sum_ <= cost + 0.01 and proof["bound"] <= told + 0.01, "this road is not cheaper than the bound", f"it costs {more} more")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("site", type=Path)
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    ground = Ground(args.site)
    said = json.loads((args.folder / "road.json").read_text())
    root = ET.parse(args.folder / "road.xml").getroot()
    alignment = root.find(f"{NS}Alignments/{NS}Alignment")
    rules, line = Rules(said["speed"], said["icy"]), Line(alignment)
    profile = Profile(alignment.find(f"{NS}Profile/{NS}ProfAlign"))
    the_line(line, rules)
    the_banking(alignment, line, rules)
    the_profile(ground, line, profile, rules)
    the_surface(root.find(f"{NS}Surfaces/{NS}Surface"), ground, line, profile, rules)
    the_findings(said)
    the_costs(said, ground, line, profile, rules)
    print(f"\n{'Everything is as it was said to be.' if not check.failed else f'{check.failed} things are not as they should be.'}")
    return 1 if check.failed else 0


if __name__ == "__main__":
    sys.exit(main())
