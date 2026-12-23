#!/usr/bin/env python3
"""Gets the ground and the road that is there today for a place, and writes both to sites/.

    tools/site.py                       all places
    tools/site.py rattlesnake           one of them
    tools/site.py --offline             from what is already in data/raw

The ground is the 1/3 arc-second elevation model of the U.S. Geological Survey, brought to a square grid of 10 metres by its server. The
roads are from the Census Bureau's TIGER/Line. Both are in the public domain. Only the Python standard library is needed."""

import argparse, array, json, math, pathlib, struct, sys, time, urllib.parse, urllib.request

HERE = pathlib.Path(__file__).resolve().parent.parent
GROUND = "https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer/"
ROADS = "https://tigerweb.geo.census.gov/arcgis/rest/services/TIGERweb/Transportation/MapServer/6/query"
UNIT = 0.02  # heights are stored in steps of 2 cm; the model itself is far less exact

PLACES = {
    "rattlesnake": dict(
        title="Rattlesnake Grade", about="State Route 129 in Asotin County, Washington, mileposts 5 to 9",
        epsg=26911, tile="n47w118", window=(479000, 5097600, 484000, 5103600), road="State Rte 129",
        ends=((481215, 5099288), (482029, 5101161)), speed=25, icy=False),
    "spirit": dict(
        title="Spirit Lake Highway", about="State Route 504 in Cowlitz County, Washington, mileposts 30 to 34",
        epsg=26910, tile="n47w123", window=(541500, 5125500, 550500, 5132500), road="State Rte 504",
        ends=((544068, 5130369), (547915, 5128739)), speed=50, icy=False),
}


def get(url, fields, path):
    """Asks a server, up to three times."""
    url += "?" + urllib.parse.urlencode(fields) if fields else ""
    for attempt in range(3):
        try:
            with urllib.request.urlopen(url, timeout=90) as answer:
                path.write_bytes(answer.read())
            return
        except OSError as e:
            print(f"{path.name}: {e}", file=sys.stderr)
            time.sleep(5 * (attempt + 1))
    sys.exit(f"could not get {path.name}")


def fetch(name, place, raw):
    west, south, east, north = place["window"]
    box, epsg = f"{west},{south},{east},{north}", place["epsg"]
    # Only this tile of the 10 m model, not whatever is newest at each place
    get(GROUND + "query", dict(where=f"Name='{place['tile']}'", outFields="OBJECTID,Name,title,pubdate", returnGeometry="false", f="json"),
        raw / f"{name}-tile.json")
    found = json.loads((raw / f"{name}-tile.json").read_text())["features"]
    number = next(f["attributes"]["OBJECTID"] for f in found if "1/3 Arc Second" in (f["attributes"].get("title") or "") or len(found) == 1)
    get(GROUND + "exportImage", dict(
        bbox=box, bboxSR=epsg, imageSR=epsg, size=f"{(east - west) // 10},{(north - south) // 10}", format="tiff", pixelType="F32", noData=-9999,
        interpolation="RSP_BilinearInterpolation", mosaicRule=json.dumps(dict(mosaicMethod="esriMosaicLockRaster", lockRasterIds=[number])),
        f="json"), raw / f"{name}.json")
    get(json.loads((raw / f"{name}.json").read_text())["href"], None, raw / f"{name}.tif")
    get(ROADS, dict(geometryType="esriGeometryEnvelope", geometry=box, inSR=epsg, outSR=epsg, outFields="NAME", f="json"), raw / f"{name}-road.json")


def tiff(data):
    """Heights from a TIFF with tiles or strips of 32-bit floats that are not compressed: columns, rows, and rows from north to south"""
    order = "<" if data[:2] == b"II" else ">"
    read = lambda form, at: struct.unpack_from(order + form, data, at)
    at, tags = read("I", 4)[0], {}
    for i in range(read("H", at)[0]):
        tag, kind, count = read("HHI", at + 2 + 12 * i)
        form = {1: "B", 2: "c", 3: "H", 4: "I", 12: "d"}.get(kind)
        if form:
            place = at + 10 + 12 * i
            tags[tag] = read(f"{count}{form}", place if count * struct.calcsize(form) <= 4 else read("I", place)[0])
    columns, rows = tags[256][0], tags[257][0]
    assert tags[258] == (32,) and tags[259] == (1,) and tags[339] == (3,), "not plain 32-bit floats"
    wide, high = (tags[322][0], tags[323][0]) if 322 in tags else (columns, tags[278][0])
    grid = [[0.0] * columns for _ in range(rows)]
    across = -(-columns // wide)
    for i, start in enumerate(tags.get(324) or tags[273]):
        left, top = i % across * wide, i // across * high
        for y in range(top, min(top + high, rows)):
            values = read(f"{wide}f", start + 4 * wide * (y - top))
            grid[y][left:left + wide] = values[: columns - left]
    # The first tie point and the size of a cell say where the grid is; values belong to the middles of the cells.
    size, west, north = tags[33550][0], tags[33922][3], tags[33922][4]
    return columns, rows, size, west + size / 2, north - size / 2 - (rows - 1) * size, grid


def section(paths, ends):
    """The part of the road between two points"""
    line = max((p for p in paths), key=len)
    near = lambda p: min(range(len(line)), key=lambda i: math.dist(line[i], p))
    a, b = near(ends[0]), near(ends[1])
    return line[a : b + 1] if a < b else line[b : a + 1][::-1]


def write(name, place, raw):
    columns, rows, cell, x, y, grid = tiff((raw / f"{name}.tif").read_bytes())
    values = [v for row in reversed(grid) for v in row]  # from south to north
    lowest = math.floor(min(values))
    assert lowest > -400 and max(values) - lowest < 65535 * UNIT, "holes in the ground, or too high"
    packed = array.array("H", (round((v - lowest) / UNIT) for v in values))
    if sys.byteorder == "big":
        packed.byteswap()
    (HERE / "sites" / f"{name}.bin").write_bytes(packed.tobytes())
    found = json.loads((raw / f"{name}-road.json").read_text())["features"]
    line = section([p for f in found if f["attributes"]["NAME"] == place["road"] for p in f["geometry"]["paths"]], place["ends"])
    line = [[round(a, 1), round(b, 1)] for a, b in line]
    site = dict(title=place["title"], about=place["about"], epsg=place["epsg"], speed=place["speed"], icy=place["icy"],
                corner=[x, y], cell=cell, columns=columns, rows=rows, lowest=lowest, unit=UNIT, road=line)
    text = json.dumps(site, indent=1).replace("[\n   ", "[").replace(",\n   ", ", ").replace("\n  ]", "]")
    (HERE / "sites" / f"{name}.json").write_text(text + "\n")
    length = sum(math.dist(a, b) for a, b in zip(line, line[1:]))
    print(f"{name}: {columns} x {rows} heights from {min(values):.1f} to {max(values):.1f} m, {len(line)} points of road, {length:.0f} m")


if __name__ == "__main__":
    ask = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ask.add_argument("places", nargs="*")
    ask.add_argument("--offline", action="store_true")
    options = ask.parse_args()
    raw = HERE / "data" / "raw"
    raw.mkdir(parents=True, exist_ok=True)
    for name in options.places or PLACES:
        if not options.offline:
            fetch(name, PLACES[name], raw)
        write(name, PLACES[name], raw)
