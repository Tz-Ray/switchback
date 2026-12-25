# How it works

A road needs three decisions: where it goes, how high it lies at each place, and where the earth goes. They depend on each other. This
program makes them one after the other, but each knows what the next one will say.

The rules and prices, with their sources, are in [research.md](research.md).

## 1. The ground and the road in it

The ground is a grid of heights, 10 m apart. At a station, the road is a cross-section: two lanes of 12 ft and shoulders of 4 ft, banked and
widened in curves, a ditch where the ground is higher, and slopes of 1 in 1 up and 1 in 1.5 down until they meet the ground. Inside a curve
the earth is taken away down to the road as far as a driver has to look across it
([corridor.rs](../crates/road/src/corridor.rs)).

Banking and widening both grow evenly along the spiral before a curve. That spiral is as long as Exhibit 1250-8 asks for lanes of 12 ft. What
the exhibit adds where a road is wider is not counted, and the manual's tapers for the widening, 1 in 25 or 1 in 15, are not kept in sharp
curves.

For the best heights, each station needs a function: so much to cut and so much to fill for each height. On a mountainside this function
**jumps**. One hand higher, and the slope of a fill misses a bump and runs on forty metres down the hill. So there are three versions:

- **The truth**, taken straight from the ground. All costs that are reported come from here.
- **A convex table** ([section.rs](../crates/road/src/section.rs)), a convex function close to the truth. With convex functions the best
  heights can be found. It has an entry just before each jump. At its entries it is never above the truth, and between them by about a square
  metre at most, as far as a test has seen.
- **A smooth one**, in which slopes fade out over a metre. It is only for moving the line, because nothing can be learned from a function
  that jumps.

## 2. A first line

[search.rs](../crates/road/src/search.rs) looks for the cheapest way over states of place (20 m), direction (24), height above the ground (17)
and the curve the road is in. It is an A* search with a lower bound for what is left, made a little too hasty on purpose. Its pieces are real
arcs of three radii and straights, all long enough for the spirals that join them. So what it finds is already a road that a car could
follow, and nothing has to be fitted to it afterwards. Eight variants search differently, and each finds two lines.

## 3. Moving the curves

The line is a list of circles: centre, radius, side. Straights and [clothoids](../crates/road/src/plan.rs) between them follow from that. A
road of 40 curves has 120 unknowns. For each line the best heights are found as in step 4, so the cost of a line is the cost of the *best*
road on it.

How does this cost change if a circle moves by a centimetre? Solving everything again 120 times would take too long. But around the best
heights and prices, small changes of them make no difference (the envelope theorem). So heights and prices can stay as they are, and only
the few stations near the curve are looked at again (`Nearly` in [layout.rs](../crates/road/src/layout.rs)). With these slopes, and an
estimate of the second derivatives that gets better with each step (BFGS), a small quadratic program says where all circles should go, no
further than the estimate has proved right. From time to time a curve is left out to see whether the road gets cheaper without it.

## 4. The best heights, with a proof

Heights at stations 5 to 20 m apart are the unknowns. The cost is digging, filling, and carrying earth to where it is needed, or bringing it
and taking it away. Carrying has a dual: a price for earth at each station, which changes from one station to the next by no more than a metre
of carrying costs. Then the least cost is where the best heights meet the worst prices, and an interior-point method finds both
([profile.rs](../crates/road/src/profile.rs)). Its linear systems couple only neighbours, so the time grows with the length of the road and
not faster. Rules for legs of a hairpin, one above the other, couple stations far apart. They are few, and are added with Woodbury's formula.

**The proof.** Take any prices for earth and for each rule (a grade at its limit, a crest at its limit). Then for every profile that keeps
the rules

> cost ≥ sum over all stations of the least of *(its cut and fill at these prices + a multiple of its height)* − what the rules allow, at
> their prices

and the right side is a separate small problem for each station. So whoever has the prices can work out the bound without knowing how they
were found. The program writes them to `road.json`.

The prices come from the convex tables, but the bound that is reported does not. [proof.rs](../crates/road/src/proof.rs) finds the least at
each station on the ground itself, jumps and all. It uses one fact only: the higher the road, the less there is to cut and the more to fill.

**Which rules.** While a road is planned, two limits are stricter than what the check asks. Slopes have to end within 57 m instead of 60, and
one leg of a hairpin keeps so far away from the next that a slope and a metre fit between them. A road that passes the check may be cheaper
than these allow. So the best heights are found once more without them, only for the prices, and the proof uses nothing but rules that are
checked: the grade, crests, sags, slopes that end within 60 m, and both ends on the ground.

**What is not proven:** that no other *line* is better. The bound is for the heights on this line.

## 5. Heights that can be built

The best heights bend a little everywhere. [grades.rs](../crates/road/src/grades.rs) turns them into straight grades joined by parabolas. In
the grades, places and lengths of the parabolas all design rules are linear, and the heights nearly so. It improves them by sequential convex
programming, adds parabolas as long as each saves more than 6 m of paving costs, and leaves out those that do not.

The last stage goes back to the truth. A slope that just catches a bump saves a lot, and a convex table can only show that for a small range
of heights. So the tables are made anew around the road as it is, for ±6, 3, 1.5 and 0.75 m, and each result counts only if the true costs
are lower.

## 6. The check

[check.rs](../crates/road/src/check.rs) goes along the finished road every 5 m and measures 15 things, 12 of them rules that must hold.
Sight is measured by looking: from 3.5 ft above the lane to something 2 ft high on the same lane, along a straight line over the finished
ground, in both directions. The distance is that along the middle of the lane.

[verify.py](../tools/verify.py) checks the result once more, and shares no code with the rest. It reads the LandXML file as any other program
would, integrates the curvature numerically, digs the road into the ground, solves the carrying of earth by dynamic programming over the
prices, and proves the bound by branch and bound. It covers

- the drawing: that pieces join, that centres, corners and angles fit them, and that the finished surface lies where line, profile and banking
  put it, with slopes that end on the ground, points every 5 m, and no triangle missing between them except where it would be turned over;
- 10 of the 12 rules: radius, banking and the length over which it begins, grade, crests, sags, the length of curves in the profile, that they
  do not overlap, how far slopes reach, and both ends;
- the costs and the bound. It knows the rules itself and takes no limits from `road.json`.

It does not cover what a driver sees, nor slopes of different legs that overlap. For these two it only insists that `road.json` has them among
the rules that must hold, and kept. [test_verify.py](../tools/test_verify.py) gives it roads with mistakes, which it has to refuse.

It looks at the ground every half metre, the program every metre. Looking at it every 12 cm changes the earthworks of either road here by
0.8 %. So that is how exact the costs are, for these prices and this model of the ground. The two programs have to agree on the earthworks to 1 %
and on the bound to 0.4 %, or to a dollar for each metre of road where that is more: on level ground a percentage says nothing.

It was worth writing. It found, among others:

- earthworks that were 4 % too low, because the tables were smooth where the ground jumps;
- a bound that was 1.9 % too high, because the tables did not know the heights just before the jumps.

And measuring sight exactly instead of every 5 m showed that a bench 2 ft above the road, which is fine on a level road, hides the road
behind a crest.
