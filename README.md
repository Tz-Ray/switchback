# switchback

**[Lay out a road yourself, in the browser](https://tz-ray.github.io/switchback/)**

Give it a mountain, two places and a speed. It lays out a road between them by the design manual, as cheaply as it can, and proves how much
cheaper the heights of that road could be at most.

![The page: a map of a canyon with the new road in red, its cuts in brown and its fills in green, and below it the profile](docs/images/page.jpg)

- **It finds the line by itself,** hairpins included, from the shape of the ground alone. Then it moves every curve to where the whole road
  gets cheapest.
- **It proves the heights.** For the line it chose, no profile within the rules has earthworks for less than a certain sum. The road comes with
  a list of numbers from which anybody can work out that sum again.
- **Another program checks the result.** [tools/verify.py](tools/verify.py) needs nothing but Python and shares no code with the rest. It
  goes through 10 of the 12 rules, the drawing, the costs and the proof. What a driver sees and whether slopes of different legs overlap,
  only the program itself checks.
- **It is a web page, too.** One file of 2 MB, without a server. Drag the ends of the road, watch four searches compete, and drive the result.
- **It writes LandXML,** which programs for road design read.

![From the driver's seat: a cut on the left, and the road again on the other side of the valley, behind the next bend](docs/images/drive.jpg)

## Two real roads

Both sites are in Washington State. The program gets the ground, the two ends and a design speed, and never sees the road that is there.

| | Rattlesnake Grade, SR 129 | | Spirit Lake Highway, SR 504 | |
|---|---|---|---|---|
| Design speed | 25 mph | | 50 mph | |
| | **this road** | today's line | **this road** | today's line |
| Length | 5.32 km | 6.45 km | 6.51 km | 6.51 km |
| Sharpest curve | 41 m, as sharp as allowed | about 26 m | 232 m, as sharp as allowed | about 160 m |
| Earthworks and paving | 9.24 million $ | 16.41 million $ | 6.33 million $ | 6.16 million $ |
| Earthworks alone | 4.99 million $ | | 1.12 million $ | |
| No heights on this line can do it for less than | 4.57 million $ | | 1.04 million $ | |
| So it is at most so much above the least | 9.2 % | | 7.5 % | |
| Rules that must hold | 12 of 12 kept | | 12 of 12 kept | |

"Today's line" is the line of the real road, with the best heights this program finds for it, at the same prices. **This does not show that
the real roads are badly made.** They were built for other rules, some of them long ago, and by people who knew the rock, the water and
the owners of the land. The line comes from census maps and can be off by metres, which costs much on a steep slope. And at Spirit Lake
the ground already has the real road in it, so building there again looks cheaper than it was.

At Rattlesnake Grade it finds a road of its own, with other hairpins. At Spirit Lake it finds nearly the line that the engineers chose around
1990, although it was told only where to begin and to end; the dip that their road left in the ground may have shown it the way. It is a little
dearer than theirs, because its curves are wide enough for 50 mph and about three of theirs, by today's manual and as far as a
census map tells, are not.

![Spirit Lake Highway: the new road in red lies almost everywhere on the thin black line of the real one](docs/images/spirit.jpg)

## How it works

1. **Search.** A* over place, direction and height above the ground, with real arcs and room for spirals. What it finds is a road already.
2. **Move the curves.** A road of 40 curves has 120 unknowns. How the cost of the *best* road on a line changes with each of them follows from
   prices for earth along the road, without solving anything again. Sequential quadratic programming does the rest.
3. **Best heights.** Cutting, filling and carrying earth is a convex problem over the heights and the prices of earth. An interior-point
   method solves it, and its prices are the proof.
4. **Heights that can be built.** Straight grades and parabolas that keep all rules. How far they are above the proven limit is in the
   table above.
5. **Check.** 15 things along the finished road, 12 of which must hold. Sight is measured by looking.

[docs/method.md](docs/method.md) tells it properly, [docs/research.md](docs/research.md) has the rules and prices with their sources.

```
 crates/road   geometry, earthworks, search, optimisation, proof and checks, without any dependency
 crates/job    puts these together for a site
 crates/cli    the program                                   crates/web   the same, compiled for the page
 web/          the page: TypeScript and WebGL 2, no framework and no library
 tools/        verify.py checks a road, site.py makes a site from public data
 sites/        two pieces of Washington State                results/     their roads
```

## Try it

```sh
cargo run --release -p switchback -- sites/rattlesnake.json --out out/rattlesnake   # takes a while; --searches 1 --tries 1 is quicker
python3 tools/verify.py sites/rattlesnake.json out/rattlesnake

cd web && npm ci && npm run engine && npm run build                                 # the page: web/dist/index.html
```

It needs Rust 1.88 or newer, for the page with the target `wasm32-unknown-unknown`, and Node 24. For another place, add it to the list in
`tools/site.py`, which gets the ground and the road that is there from public servers.

## What to know before believing this

- **This is a study, not a design.** It knows the shape of the ground and nothing else: not the rock, landslides, water, or who owns the land.
  An engineer has to answer for a real road.
- **The proof is about the heights,** on the line that was found. It says nothing about other lines. There may be cheaper ones, and different
  searches do end at different roads.
- **The prices are assumptions:** 26 $ to cut a cubic metre, 6.50 $ to fill one, 0.40 $ to carry one 100 m, 800 $ for a metre of paved road.
  Drainage, guard rails, walls, bridges and land are not in them.
- **The ground is known every 10 m.** Slopes are the same everywhere: 1 in 1 for a cut, 1 in 1.5 for a fill.
- **The rules are those that a program can check.** They are from the design manual of the state's transportation department, and where that has
  none, from Montana's. Spirals are drawn although Washington no longer asks for them, because without them a car could not follow the line.
- **Three pieces of advice in the manuals are not followed:** many curves are shorter than 500 ft, some that turn the same way are close
  together, and some stretches are flatter than the 0.5 % that let water run off.
- **Wider curves would need more room to begin.** The banking begins over the length that the manual asks for with lanes of 12 ft. In curves
  the road is wider, and what the manual adds for that is not counted. With it, many spirals here would be too short. The widening itself
  begins with the spiral, too, and in sharp curves much faster than the 1 in 25, or 1 in 15 above 6 ft, that the manual allows.

## Data

Heights: U.S. Geological Survey, 3D Elevation Program. Lines of today's roads: U.S. Census Bureau, TIGER/Line. Both are in the public domain.
Neither agency has anything to do with this program.

The page contains parts of a few Rust packages and of Rust's standard library. Their licences are in
[web/THIRD-PARTY.txt](web/THIRD-PARTY.txt), and at the foot of the page.
