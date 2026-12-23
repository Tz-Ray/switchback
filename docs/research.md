# Road layout over real terrain: research notes

State of the sources: 2026-12-23. This file collects numbers, formulas and file formats for a program that lays out a two-lane rural road over a terrain model, checks every design rule, computes earthwork and writes LandXML. It is not engineering advice: a licensed engineer must approve any road that is built.

**Evidence marks.** Every number has a link, or one of these marks. They matter; please keep them when numbers move into code.

| Mark | Meaning |
|---|---|
| [T] | read in the text of the source document itself |
| [Q] | read through a summarising web reader, not in the raw text; check before a release |
| [X] | seen only in a search-result extract |
| [C] | own computation or derivation |
| [M] | from memory, no free source found; do not cite as fact |

Sections 3 to 6 were written separately and define their own marks at the start.

**Contents**

- 0 Decisions and default rule set
- 1 Design criteria for two-lane rural roads
- 2 Earthwork, volumes and costs
- 3 LandXML 1.2 and IFC 4.3
- 4 Elevation and other data, three places
- 5 Prior art and test cases
- 6 Numerics of clothoids
- 7 Where sources contradict each other
- 8 What is not verified

## 0. Decisions and default rule set

### 0.1 Recommended decisions

| Topic | Decision | Reason |
|---|---|---|
| Base standard | WSDOT Design Manual M 22-01.24 (November 2026) for the three Washington sites, filled up with the Montana Road Design Manual | both are free, recent, and quote the AASHTO values; WSDOT alone has no spirals and few low-speed rules |
| Rule profiles | make the rule set a data file with at least two profiles: `wsdot-2026` and `low-volume` (British Columbia section 510, Iowa agricultural access) | the numbers differ a lot at 20 to 40 mph (section 7) |
| Units | compute in metres, store each rule in the unit of its source, convert once | tables are rounded in their own unit; converting rounded tables gives false failures |
| Tables or formulas | search with the smooth formulas, check with the published tables | optimisers need derivatives, reviewers want the table value |
| Superelevation in the optimiser | closed form of British Columbia, `e = V²/(127R + zV²)` | smooth and monotone; at most a few tenths of a percent above AASHTO method 5 |
| Superelevation in the check | table or method 5 code (1.4) | that is what US manuals print |
| Maximum superelevation | 8 %; 6 % where snow and ice are regular (SR 20) | WSDOT 1250.03 |
| Spirals | keep them in the geometry core, make their use a profile switch | WSDOT no longer uses them, British Columbia and North Carolina do (1.6) |
| Vertical curves | parabola only, minimum length 3V (ft, mph) | same in WSDOT and Montana |
| Slope template | cut and fill slope by height class from Montana, rock slopes from the WSDOT rock table | the only free table by height that was found |
| Volumes | average end area with exact areas at close stations, curvature factor always on | 2.4 |
| Design speed | an input. Never the posted speed | the hairpin on SR 20 has a radius near 110 m under a 60 mph limit (section 4) |

### 0.2 Rules the checker should report

`V` design speed in mph, `R` ft, `A` algebraic grade difference in percent, `L` curve length in ft, `S` stopping sight distance (SSD) in ft, `G` grade in percent. "Hard" means the program should refuse, "soft" means it should warn.

| Id | Rule | Limit | Clause | Kind |
|---|---|---|---|---|
| H1 | minimum radius | `R ≥ V²/(15(emax + fmax))`, table 1.3 | WSDOT Ex. 1250-3 to 1250-6; Montana 3.2.3 | hard |
| H2 | superelevation matches radius | table or method 5, rounded to whole percent | WSDOT 1250.03 | hard |
| H3 | runoff length | `LB(1 + 0.04167X)`, table 1.5 | WSDOT 1250.06, Ex. 1250-8 | hard |
| H4 | room between reverse curves | both runoffs fit | WSDOT 1250.06; Montana 3.3.7 | hard |
| H5 | compound curves | short radius at least 2/3 of the long one | WSDOT 1210.02; Montana 3.3.9 | soft |
| H6 | curve length | at least 500 ft (WSDOT) or 15V (Montana) | WSDOT 1210.02(3); Montana 3.2.5 | soft |
| H7 | angle point without curve | table 1.7 | WSDOT Ex. 1210-1 | hard |
| H8 | sight line inside the curve | `M = R(1 - cos(28.65° S/R))` free of objects 2.0 ft or higher | WSDOT 1260.03(4), Ex. 1260-8 | hard |
| H9 | broken-back curves | avoid; at least 200 ft of normal crown between | Montana 3.3.8 | soft |
| H10 | curve widening | table 1.13 | WSDOT 1240.02(1), Ex. 1240-1 | soft |
| V1 | maximum grade | table 1.9 | WSDOT 1220.02(3), Ex. 1220-2 | hard |
| V2 | minimum grade | 0.5 % desirable, 0.2 % in cuts | Montana 4.3.2 | soft |
| V3 | length of steep grade | 10 mph truck speed loss | WSDOT 1220.02(5), 1270.02(2) | soft |
| V4 | crest curve | `L ≥ Kc A`, table 1.10 | WSDOT 1260.03(2), Ex. 1260-1 | hard |
| V5 | sag curve | `L ≥ Ks A` | WSDOT 1260.03(3) | hard |
| V6 | vertical curve length | the greater of 3V and S | WSDOT 1220.02(2) | hard |
| V7 | flat spot on a curve | `K ≤ 167` | Montana 4.4; TxDOT 4.8 | soft |
| C1 | combined alignment | no horizontal curve begins or ends at a crest top; no sharp curve at a sag bottom; no flat profile at a superelevation flat spot | WSDOT 1220.03 | soft |
| X1 | lane and shoulder width | table 1.14 | WSDOT Ex. 1231-1, 1239-1 | hard |
| X2 | side slopes | table 2.1 | Montana baseline criteria | soft |
| X3 | clear zone | table 1.15 | WSDOT Ex. 1600-3 | soft |
| P1 | passing sight distance | table 1.11; report the share of the road that has it | WSDOT 1260.04, Ex. 1260-10 | report only |

### 0.3 Traps in one place

1. **The old road is in the terrain model**, at 1 m and on SR 20 also at 10 m. The optimiser will find it and get free earthwork (4.7).
2. **Two Autodesk patents** are close to "grid search, then smoothing" (5.4). Have them read before the search design is fixed.
3. **Point order in LandXML is northing, easting.** The schema accepts a swap without complaint (3.3, 3.10).
4. **Haul cost is not additive along a search path** (5.3). A lattice search that treats it as additive is not optimal in its own graph.
5. **Do not mix K tables.** British Columbia low-volume tables use a 150 mm object, AASHTO uses 2.0 ft (1.10).
6. **Metric tables from Canada are not the US tables converted.** Friction, radius and passing distances differ (section 7).
7. **Table values are rounded up**, so a computed 300.3 ft fails against 305 ft. Decide for each rule whether the formula or the table governs, and print which one it was.
8. **WSDOT gives distances in feet and superelevation in whole percent.** A continuous e from the optimiser must be rounded before the check, and then the runoff changes too.
9. **R for sight distance is the centre line of the inside lane**, not the road axis (1.12).
10. **Mass-haul volumes need one state of the material.** Convert cut to compacted volume before adding (2.3).

## 1. Design criteria for two-lane rural roads

### 1.0 Sources and their status

| Short name | Document | Edition | How read |
|---|---|---|---|
| WSDOT | Design Manual M 22-01.24, chapters [1210][rd-w1210], [1220][rd-w1220], [1231][rd-w1231], [1239][rd-w1239], [1240][rd-w1240], [1250][rd-w1250], [1260][rd-w1260], [1270][rd-w1270], [1600][rd-w1600] | Nov 2026 | [T] |
| WSDOT local | Local Agency Guidelines M 36-63.43, [chapter 42][rd-lag] | Dec 2024 | [T] |
| Montana | MDT Road Design Manual, [chapter 3][rd-mt3], [chapter 4][rd-mt4], [baseline criteria guide][rd-mtb], [appendix H][rd-mth] | 2026 edition by its web listing [X] | [T] |
| TxDOT | Roadway Design Manual, [4.7 horizontal][rd-tx47], [4.8 vertical][rd-tx48], [5.1 local roads][rd-tx51], [6.1 collectors][rd-tx61] | read 2026-12 | [Q] |
| BC | British Columbia supplement to the TAC guide, [section 330][rd-bc3], [section 510 low-volume roads][rd-bc5] | April 2019 | [T] |
| Iowa | [I.M. 3.210][rd-ia] design guides for county roads | March 2023 | [T] |
| North Carolina | [Roadway Design Manual, part I][rd-nc] | pages dated July 2013, quotes AASHTO 2011 | [T] |
| Indiana | [Design Manual chapter 43][rd-in] | 2012 | [T] |
| Wisconsin | [FDM 11-10 exhibit 5.1][rd-wi] | Aug 2022 | [T] |
| FAO | Watershed management field manual, forest roads, [chapter 2][rd-fao2], [chapter 3][rd-fao3] | 1989/1998, uses US Forest Service material | [Q] |

Not readable: the Federal Lands design manual (PDDM), Forest Service handbooks and the free FHWA pages refused automated reading (403) or timed out. AASHTO itself is not free; its values appear here as quoted by the states.

### 1.1 Stopping sight distance

Reaction time 2.5 s, deceleration 11.2 ft/s² (3.4 m/s²), eye 3.5 ft, object 2.0 ft ([WSDOT 1260.03][rd-w1260], [Montana 4.4][rd-mt4]) [T].

```
US:      S = 1.47 V t + V² / (30 (a/32.2 + G/100))          ft, mph
metric:  S = 0.278 V t + V² / (254 (a/9.81 + G/100))        m, km/h      G > 0 uphill
```

The metric form for level ground is often written with `0.039 V²/a`. The exact factor is 1/25.92 = 0.0386, so that form is up to 1 m longer; the rounded table is the same [C].

Table 1.1, US customary (ft). Level values and K: [WSDOT Ex. 1260-1][rd-w1260]; grades: WSDOT Ex. 1260-2; the 20 mph row: [Montana Ex. 4-4][rd-mt4] [T].

| V mph | formula [C] | S level | -9 % | -6 % | -3 % | +3 % | +6 % | +9 % |
|---|---|---|---|---|---|---|---|---|
| 20 | 111.8 | 115 | | | | | | |
| 25 | 151.8 | 155 | 173 | 165 | 158 | 147 | 143 | 140 |
| 30 | 196.5 | 200 | 227 | 215 | 205 | 190 | 184 | 179 |
| 35 | 246.0 | 250 | 287 | 271 | 257 | 237 | 229 | 222 |
| 40 | 300.3 | 305 | 354 | 333 | 315 | 289 | 278 | 269 |
| 45 | 359.4 | 360 | 427 | 400 | 378 | 344 | 331 | 320 |
| 50 | 423.3 | 425 | 507 | 474 | 446 | 405 | 388 | 375 |
| 55 | 492.0 | 495 | 593 | 553 | 520 | 469 | 450 | 433 |
| 60 | 565.5 | 570 | 686 | 638 | 598 | 538 | 515 | 495 |

The level column is the formula rounded up to 5 ft. The grade columns are rounded to 1 ft and agree with the formula [C].

Which grade counts: WSDOT uses the level value below 3 % and the grade value from 3 %, with interpolation or the equation. Montana ignores upgrades and tells the designer not to interpolate. On a two-lane road both directions use the same pavement, so the downhill direction governs.

Table 1.2, metric. Design values from [BC tables 510.B and 510.C][rd-bc5] [T]; formula with 0.039 [C].

| V km/h | formula | S level | -3 % | -6 % | -9 % | +3 % | +6 % | +9 % |
|---|---|---|---|---|---|---|---|---|
| 30 | 31.2 | 35 | 35 | 35 | 35 | | | |
| 40 | 46.2 | 50 | 50 | 50 | 53 | 45 | 44 | 43 |
| 50 | 63.5 | 65 | 66 | 70 | 74 | 61 | 59 | 58 |
| 60 | 83.0 | 85 | 87 | 92 | 97 | 80 | 77 | 75 |
| 70 | 104.9 | 105 | 110 | 116 | 124 | 100 | 97 | 93 |
| 80 | 129.0 | 130 | 136 | 144 | 154 | 123 | 118 | 114 |
| 90 | 155.5 | 160 | 164 | 174 | 187 | 148 | 141 | 136 |
| 100 | 184.2 | 185 | | | | | | |

BC prints the 90 km/h low-volume value as 185 m in table 510.I, with one second more reaction time.

### 1.2 Side friction

| V mph | 15 | 20 | 25 | 30 | 35 | 40 | 45 | 50 | 55 | 60 |
|---|---|---|---|---|---|---|---|---|---|---|
| fmax ([WSDOT Ex. 1250-3][rd-w1250]) [T] | .32 | .27 | .23 | .20 | .18 | .16 | .15 | .14 | .13 | .12 |

| V km/h | 20 | 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 |
|---|---|---|---|---|---|---|---|---|---|
| AASHTO metric [M] | .35 | .28 | .23 | .19 | .17 | .15 | .14 | .13 | .12 |
| BC/TAC, derived from table 330.B [C] | | .17 | .17 | .16 | .15 | .15 | .14 | .13 | .12 |

### 1.3 Minimum radius

`R = V²/(15(e + f))` in ft and mph; `R = V²/(127(e + f))` in m and km/h ([Montana eq. 3.2-1][rd-mt3]).

Table 1.3a (ft) [C] from the friction table; printed values in brackets where a source prints them.

| V mph | emax 4 % | emax 6 % | emax 8 % | WSDOT prints 6 / 8 / 10 % [T] | Montana prints 8 % [T] |
|---|---|---|---|---|---|
| 20 | 86 | 81 | 76 | 85 / 80 / 75 | 80 |
| 25 | 154 | 144 | 134 | 145 / 135 / 130 | 140 |
| 30 | 250 | 231 | 214 | 235 / 215 / 205 | 220 |
| 35 | 371 | 340 | 314 | 345 / 315 / 295 | 320 |
| 40 | 533 | 485 | 444 | 490 / 450 / 415 | 450 |
| 45 | 711 | 643 | 587 | 645 / 590 / 545 | 590 |
| 50 | 926 | 833 | 758 | 840 / 760 / 700 | 760 |
| 55 | 1186 | 1061 | 960 | 1065 / 965 / 880 | 960 |
| 60 | 1500 | 1333 | 1200 | 1340 / 1205 / 1095 | 1200 |

WSDOT computes `6.682 V²/(e + f)` with e and f in percent, which is 1/14.97 instead of 1/15, and rounds up to 5 ft. Montana rounds up to 10 ft. That explains all differences of up to 6 ft [C].

Table 1.3b (m) [C] with the AASHTO metric friction [M]:

| V km/h | 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 |
|---|---|---|---|---|---|---|---|---|
| emax 4 % | 22 | 47 | 86 | 135 | 203 | 280 | 375 | 492 |
| emax 6 % | 21 | 43 | 79 | 123 | 184 | 252 | 336 | 437 |
| emax 8 % | 20 | 41 | 73 | 113 | 168 | 229 | 304 | 394 |
| BC prints, 6 % ([table 330.D][rd-bc3]) [T] | | | 90 | 130 | 190 | 250 | 340 | 440 |

**Downgrades.** BC increases the radius on downgrades steeper than 3 %: `R = Rmin (1 + (G - 3)/10)`, G as a positive number ([330.01][rd-bc3]) [T]. No US source with such a rule was found. It is cheap to add and sensible for mountain sites.

**Maximum superelevation.** WSDOT allows up to 10 % and prefers the 10 % chart for open highways; the 8 % and 6 % charts have stated uses, 6 % with justification in mountainous areas. Where snow and ice are regular it limits the rate to 6 % ([1250.03][rd-w1250]) [T]. Montana uses 8 % for paved rural roads and 4 % for gravel ([baseline criteria][rd-mtb]) [T].

### 1.4 Superelevation above the minimum radius (AASHTO method 5)

The formula below is from memory [M], but it was checked against four published tables and reproduces them [C]. `V_R` is the average running speed.

```python
F  = {15:.32,20:.27,25:.23,30:.20,35:.18,40:.16,45:.15,50:.14,55:.13,60:.12}   # fmax, mph
VR = {15:15,20:20,25:24,30:28,35:32,40:36,45:40,50:44,55:48,60:52}             # running speed, mph

def e_method5(V, R, emax, g=15.0):          # g = 127 with metric tables; emax and result as ratios
    fm, vr = F[V], VR[V]
    ir, irmin, irpi = 1/R, g*(emax+fm)/V**2, g*emax/vr**2
    h  = emax*V**2/vr**2 - emax
    s1 = h/irpi
    s2 = (fm - h)/(irmin - irpi)
    mo = irpi*(irmin - irpi)*(s2 - s1)/(2*irmin)
    if ir <= irpi: f = mo*(ir/irpi)**2 + s1*ir
    else:          f = mo*((irmin - ir)/(irmin - irpi))**2 + h + s2*(ir - irpi)
    return V**2/(g*R) - f
# metric running speed, km/h: 20:20 30:30 40:40 50:47 60:55 70:63 80:70 90:77 100:85   [M]
```

Normal crown (NC) is kept while the formula gives less than 1.5 %; the reverse crown (RC) is used from there to 2 %. This convention reproduces the tables [C].

| Check | Published | Formula |
|---|---|---|
| 40 mph, 8 %: NC, RC, 3, 4, 5, 6, 7 % ([Montana Ex. 3-5][rd-mt3], [TxDOT 4.7][rd-tx47]) | 5410, 3970, 2510, 1770, 1310, 970, 720 ft | 5422, 3975, 2516, 1773, 1308, 971, 721 |
| 60 mph, 8 %: NC, RC, 4, 6, 7 % (same) | 11500, 8440, 3890, 2320, 1820 | 11466, 8452, 3898, 2323, 1823 |
| 40 mph, 6 %: NC, RC, 4 % (TxDOT; [Iowa table][rd-iaA] 5230, 3770, 1440) | 5230, 3770, 1440 | 5234, 3773, 1447 |
| 50 mph, 4 %: NC, RC ([Wisconsin][rd-wi]) | 7220, 4940 | 7237, 4955 |
| NC radius on the 10 % chart, 50 and 60 mph ([WSDOT Ex. 1250-1][rd-w1250]) | 8315, 11675 | 8295, 11651 |

Radius (ft) at which each rate is needed [C]; below NC a crown is enough:

| V mph | 8 %: NC | RC | 4 % | 6 % | 6 %: NC | RC | 4 % | 5 % | 4 %: NC | RC | 3 % |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 20 | 1638 | 1189 | 493 | 201 | 1572 | 1116 | 309 | 169 | 1412 | 906 | 253 |
| 25 | 2374 | 1728 | 734 | 336 | 2282 | 1627 | 511 | 292 | 2059 | 1345 | 438 |
| 30 | 3249 | 2371 | 1027 | 510 | 3128 | 2240 | 769 | 457 | 2835 | 1878 | 687 |
| 35 | 4263 | 3118 | 1371 | 717 | 4110 | 2952 | 1075 | 659 | 3738 | 2503 | 991 |
| 40 | 5422 | 3975 | 1773 | 971 | 5234 | 3773 | 1447 | 915 | 4780 | 3233 | 1380 |
| 45 | 6716 | 4930 | 2218 | 1246 | 6489 | 4688 | 1848 | 1193 | 5940 | 4043 | 1802 |
| 50 | 8153 | 5993 | 2719 | 1562 | 7885 | 5708 | 2304 | 1520 | 7237 | 4955 | 2298 |
| 55 | 9735 | 7166 | 3278 | 1920 | 9426 | 6838 | 2819 | 1901 | 8673 | 5974 | 2878 |
| 60 | 11466 | 8452 | 3898 | 2323 | 11114 | 8081 | 3399 | 2342 | 10256 | 7107 | 3551 |

Metric (m), emax 8 % and 6 % [C], friction and running speed [M]:

| V km/h | 8 %: NC | RC | 4 % | 6 % | 6 %: NC | RC | 4 % | 5 % |
|---|---|---|---|---|---|---|---|---|
| 30 | 435 | 316 | 130 | 52 | 417 | 296 | 80 | 44 |
| 40 | 777 | 565 | 237 | 104 | 746 | 531 | 159 | 89 |
| 50 | 1082 | 790 | 343 | 172 | 1042 | 747 | 260 | 155 |
| 60 | 1490 | 1090 | 481 | 256 | 1437 | 1033 | 383 | 237 |
| 70 | 1965 | 1442 | 647 | 360 | 1898 | 1370 | 535 | 343 |
| 80 | 2439 | 1793 | 815 | 470 | 2359 | 1708 | 692 | 458 |
| 90 | 2965 | 2185 | 1005 | 595 | 2873 | 2087 | 871 | 594 |
| 100 | 3627 | 2676 | 1240 | 747 | 3517 | 2561 | 1089 | 759 |

**Smooth closed form** ([BC 330.01.02, table 330.B][rd-bc3]) [T]:

```
e = V² / (127 R + V² z)       z = 1/emax - 1/(emax + fmax)
```

| V km/h | 40 | 50 | 60, 70 | 80 | 90 | 100 |
|---|---|---|---|---|---|---|
| z, emax 0.06 | 12.319 | 12.121 | 11.905 | 11.667 | 11.404 | 11.111 |
| z, emax 0.08 | 8.500 | 8.333 | 8.152 | 7.955 | 7.738 | 7.500 |

It equals emax at Rmin, has no branch and is easy to differentiate. It lies slightly above method 5: 4.2 % instead of 4.0 % at 60 mph and R = 3890 ft [C]. Use it in the optimiser.

**Low-speed curves.** Iowa and South Carolina prefer AASHTO method 2 (friction first) at 45 mph and below for some roads ([South Carolina chapter 14][rd-sc] [T], Iowa [X]). It gives flatter pavement. Method 5 is on the safe side.

### 1.5 Superelevation transition

Runoff is the length from a level outer lane to full superelevation. Runout is the length from normal crown to a level outer lane.

```
runoff  L  = w e / Δ            w = 12 ft lane, e full rate, Δ maximum relative gradient (ratio)
runout  TR = L · e_NC / e       e_NC = 2 %
three to four lanes: 1.5 L, more than four lanes: 2 L
```

For a two-lane road turned about its centre line one lane width counts. Source: [Montana eq. 3.3-1 to 3.3-3][rd-mt3] [T].

| V mph | 15 | 20 | 25 | 30 | 35 | 40 | 45 | 50 | 55 | 60 |
|---|---|---|---|---|---|---|---|---|---|---|
| Δ %, Montana Ex. 3-8 [T]; 15 to 25 mph back-computed from WSDOT [C] | .78 | .74 | .70 | .66 | .62 | .58 | .54 | .50 | .47 | .45 |
| Δ %, TxDOT table 4-8 [Q] | .89 | .80 | .73 | .67 | .62 | .57 | .53 | .50 | .50 | .50 |

WSDOT prints the lengths directly, for one 12 ft lane, LB in ft ([Ex. 1250-8][rd-w1250]) [T]. If the pivot is farther away: `LR = LB (1 + 0.04167 X)`, X = distance beyond 12 ft.

| e % | 15 | 20 | 25 | 30 | 35 | 40 | 45 | 50 | 55 | 60 mph |
|---|---|---|---|---|---|---|---|---|---|---|
| 2 | 30 | 30 | 35 | 35 | 40 | 40 | 45 | 50 | 50 | 55 |
| 3 | 45 | 50 | 50 | 55 | 60 | 60 | 65 | 70 | 75 | 80 |
| 4 | 60 | 65 | 70 | 75 | 75 | 85 | 90 | 95 | 100 | 105 |
| 5 | 75 | 80 | 85 | 90 | 95 | 105 | 110 | 120 | 130 | 135 |
| 6 | 90 | 95 | 105 | 110 | 115 | 125 | 135 | 145 | 155 | 160 |
| 7 | 110 | 115 | 120 | 130 | 135 | 145 | 155 | 170 | 180 | 185 |
| 8 | 125 | 130 | 135 | 145 | 155 | 165 | 180 | 190 | 205 | 215 |

Recomputing with Montana's gradients gives the same values within the 5 ft rounding (60 mph, 8 %: 213 ft, printed 215) [C].

**Where the runoff lies.** Circular curves: Montana puts 70 % on the tangent and 30 % on the curve [T]. TxDOT: 80 % up to 45 mph and 70 % from 50 mph, with 70 to 90 % acceptable [Q]. With spirals: the runoff covers exactly the spiral, the runout lies on the tangent (Montana 3.3.4) [T].

**Pivot.** At the centre line (WSDOT 1250.06, Montana 3.3.5) [T]. The difference between lane and shoulder slope must not exceed 8 % (both).

### 1.6 Spirals: when and how long

| Source | Policy | Mark |
|---|---|---|
| [WSDOT 1210.02(2)][rd-w1210] | not used any more on new roads; existing ones may stay | [T] |
| [Iowa 2A][rd-ia2a] | rarely used on current designs; avoid on bridges | [Q] |
| [Indiana chapter 43][rd-in] | should not be used | [T] |
| [Montana 3.2.1][rd-mt3] | spiral when e is 7 % or more, else a plain arc; length = runoff | [T] |
| [North Carolina 1-11][rd-nc] | required on major arterials; may be dropped on collectors, local roads, and minor arterials below 45 mph | [T] |
| [Missouri 230.1][rd-mo] | above 400 vehicles/day, below a radius given in its standard plans | [Q] |
| [BC 330.02 and 510][rd-bc3] | standard; optional at 30 to 40 km/h on low-volume roads | [T] |

Lengths in BC (m, km/h) [T], w = lane width, s = relative slope:

```
comfort          Ls = V³ / (28 R)
superelevation   Ls = 100 w e / (2 s)
appearance       Ls = V / 1.8              (two seconds of travel)
between two arcs La = Ls (R1 - R2) / R1    required when R1 > 1.5 R2
```

BC minimum lengths for two lanes at emax 6 % run from 30 to 40 m at 40 km/h, 40 to 60 m at 60 km/h and 50 to 80 m at 80 km/h (table 330.D).

AASHTO has a longest radius for which a spiral helps, and a shortest and longest length. No free page with the printed tables was found; the formulas are quoted in search extracts [X] and the results are computed [C]:

```
Rmax   = v² / a          a = 4.25 ft/s² (1.3 m/s²) [M]
Lmin   = max( sqrt(24 p R),  3.15 V³/(R C) )    p = 0.66 ft (0.20 m), C = 4 ft/s³ (1.2 m/s³)
Lmin   (metric second term)  0.0214 V³/(R C)
Lmax   = sqrt(24 · 3.3 ft · R)   (1.0 m)
Ldes   = 2 s of travel
```

| V km/h | 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 |
|---|---|---|---|---|---|---|---|---|
| Rmax, m | 53 | 95 | 148 | 214 | 291 | 380 | 481 | 594 |
| Lmin at Rmin (8 %), m | 24 | 28 | 31 | 34 | 36 | 40 | 43 | 45 |
| Lmax at Rmin (8 %), m | 22 | 31 | 42 | 52 | 63 | 74 | 85 | 97 |
| 2 s of travel, m | 17 | 22 | 28 | 33 | 39 | 44 | 50 | 56 |

At 30 km/h the comfort length exceeds the longest length, so the rules conflict there: use no spiral at hairpins [C].

**Recommendation.** One switch with three values: `none` (WSDOT), `e>=7%` (Montana), `always` (BC, North Carolina). In the last two, L = runoff length, not below Lmin and not above Lmax. For the Washington sites offer `none` as the "by the book" result, and the spiral version as an alternative.

### 1.7 Curve length, small angles, compound and reverse curves

Largest angle without a curve ([WSDOT Ex. 1210-1][rd-w1210]) [T]:

| V mph | 25 | 30 | 35 | 40 | 45 | 50 | 55 | 60 |
|---|---|---|---|---|---|---|---|---|
| angle | 2°17' | 1°55' | 1°38' | 1°26' | 1°16' | 1°09' | 1°03' | 0°57' |

- Above that angle a curve of at least 500 ft is desirable (WSDOT 1210.02(3)).
- Montana 3.2.5: 15V ft (V in mph). For angles of 5° or less: 500 ft at 5°, plus 100 ft for each degree less. Montana 3.2.4 allows angle points up to about 0.5° on rural roads.
- 15V is 600 ft at 40 mph. At a hairpin or in a canyon neither length is possible with small angles, so keep both rules soft.
- **Compound curves**: short radius at least 2/3 of the long one, total length at least 500 ft (WSDOT); at most a ratio of 1.5, and avoid on rural roads (Montana 3.3.9). Both ratios are the same limit.
- **Reverse curves**: tangent long enough for both runoffs, from full rate through level to full rate; if there is more room but not enough for a normal crown, stretch both runoffs until they meet (WSDOT 1250.06). Montana 3.3.7: at least the sum of 70 % of both runoffs; a normal crown section only if at least two runout lengths remain, otherwise rotate continuously.
- **Broken-back curves** (same direction, short tangent): avoid; Montana wants at least 200 ft of normal crown between them (3.3.8).

### 1.8 Coordination of plan and profile

From [WSDOT 1220.03][rd-w1220] [T], in own words. Do not begin or end a horizontal curve at the top of a crest. Do not place a sharp curve at the bottom of a sag. Keep the grade away from zero where superelevation passes through level, or water stands on the pavement. Avoid two vertical curves of the same kind joined by a short grade. Put bridges on straights with constant grade where practicable.

Flat-spot test [C]: with road grade G and relative gradient Δ, the outer edge has the grade G ± Δ. If |G| < Δ (0.45 to 0.78 %), one edge becomes level inside the runoff. A soft limit of |G| ≥ 0.5 % + Δ in runoffs is easy to check; the 0.5 % is a choice, not a clause.

### 1.9 Grades

Maximum grade in percent:

| Road, terrain | 15 | 20 | 25 | 30 | 35 | 40 | 45 | 50 | 55 | 60 mph | Source |
|---|---|---|---|---|---|---|---|---|---|---|---|
| WSDOT rural, level | | | 5 | 5 | 5 | 5 | 5 | 4 | 4 | 3 | [Ex. 1220-2][rd-w1220] [T] |
| rolling | | | 8 | 7 | 7 | 6 | 6 | 5 | 5 | 4 | |
| **mountainous** | | | **10** | **9** | **8** | **8** | **7** | **7** | **6** | **6** | |
| Collector (AASHTO 6-2), level | | 7 | 7 | 7 | 7 | 7 | 7 | 6 | 6 | 5 | [North Carolina 1-14][rd-nc] [T] |
| rolling | | 10 | 10 | 9 | 9 | 8 | 8 | 7 | 7 | 6 | |
| mountainous | | 12 | 11 | 10 | 10 | 10 | 10 | 9 | 9 | 8 | |
| Local (AASHTO 5-2), level | 9 | 8 | 7 | 7 | 7 | 7 | 7 | 6 | 6 | 5 | [Kentucky table 2][rd-ky] [Q], [North Carolina][rd-nc] [T] |
| rolling | 12 | 11 | 11 | 10 | 10 | 10 | 9 | 8 | 7 | 6 | |
| mountainous | 17 | 16 | 15 | 14 | 14 | 13 | 12 | 10 | 10 | | |

- The WSDOT rural row is the AASHTO row for rural arterials (Kentucky table 2 shows the same numbers) [Q].
- Short grades below 500 ft, one-way downgrades and low-volume rural collectors may be 2 percentage points steeper ([North Carolina][rd-nc], [Montana baseline][rd-mtb], which sets the limit at 2,000 vehicles/day) [T].
- BC low-volume roads, rolling/mountainous: 11/14 % at 30 and 40 km/h, 10/14 at 50, 10/13 at 60, 9/12 at 70, 8/10 at 80; 2 points more for at most 500 m ([table 510.J][rd-bc5]) [T].

**Minimum grade.** WSDOT gives no road minimum: it asks for ditch gradients of 0.3 % (paved) and 0.5 % (earth), which may differ from the road grade (1220.02(4)) [T]. Montana: 0.5 % desirable, 0.2 % minimum in cuts (4.3.2) [T].

**Critical length of grade.** The limit is the length on which a loaded truck loses 10 mph ([WSDOT 1220.02(5)][rd-w1220]). The curve is only printed as a figure (Ex. 1220-3, 1270-2). Readable data point: on 4 %, a truck entering at 60 mph is at 50 mph after 1,200 ft and at 35 mph after 4,000 ft ([Ex. 1270-3][rd-w1270]) [T]. From memory for the same criterion: about 1,700 ft at 3 %, 850 at 5 %, 700 at 6 %, 600 at 7 %, 500 at 8 % [M]. A climbing lane is due when this limit is exceeded **and** the upgrade carries more than 200 vehicles/h with more than 20 trucks/h (1270.02(2)) [T]. For mountain sites this warns on almost every design: report it, do not optimise on it.

### 1.10 Vertical curves

Parabola: `y = y0 + g1 x + (g2 - g1) x²/(2L)`, `K = L/A`.

```
crest, S < L:  L = A S² / (100 (√(2h1) + √(2h2))²)  = A S²/2158        S > L:  L = 2S - 2158/A
sag,   S < L:  L = A S² / (400 + 3.5 S)                                 S > L:  L = 2S - (400 + 3.5 S)/A
metric:        crest A S²/658          sag A S²/(120 + 3.5 S)
               h1 = 3.5 ft (1.08 m), h2 = 2.0 ft (0.60 m); headlight 2.0 ft (0.60 m), beam 1° upward
sag, comfort:  L = A V² / 46.5         (reconstruction only, WSDOT Ex. 1220-1)
```

Table 1.10 ([WSDOT Ex. 1260-1][rd-w1260], [Montana Ex. 4-4 and 4-6][rd-mt4]) [T], recomputed [C]:

| V mph | S ft | K crest | computed | K sag | computed | least L, WSDOT (ft) |
|---|---|---|---|---|---|---|
| 20 | 115 | 7 | 6.1 | 17 | 16.5 | 60 |
| 25 | 155 | 12 | 11.1 | 26 | 25.5 | 75 |
| 30 | 200 | 19 | 18.5 | 37 | 36.4 | 90 |
| 35 | 250 | 29 | 29.0 | 49 | 49.0 | 105 |
| 40 | 305 | 44 | 43.1 | 64 | 63.4 | 120 |
| 45 | 360 | 61 | 60.1 | 79 | 78.1 | 135 |
| 50 | 425 | 84 | 83.7 | 96 | 95.7 | 150 |
| 55 | 495 | 114 | 113.5 | 115 | 114.9 | 165 |
| 60 | 570 | 151 | 150.6 | 136 | 135.7 | 180 |

Published K values are computed from the **rounded** SSD and then rounded up. Using the unrounded SSD gives smaller values (40 mph: 41.8) and is wrong by table standards.

| V km/h | 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 |
|---|---|---|---|---|---|---|---|---|
| K crest, 0.60 m object [C] | 2 | 4 | 7 | 11 | 17 | 26 | 39 | 52 |
| K sag [C] | 6 | 9 | 13 | 18 | 23 | 30 | 38 | 45 |
| K crest, BC low-volume, **0.15 m object** ([table 510.I][rd-bc5]) [T] | 4 | 7 | 11 | 18 | 28 | 42 | 85 | |

- **Minimum length**: WSDOT 1220.02(2), new roads: the greater of 3V and the stopping sight distance [T]. The last column shows 3V only. Montana eq. 4.4-5: 3V. BC: V in km/h gives metres.
- With grade: replace S by the downgrade value of table 1.1.
- Changes of grade without a curve: allowed by WSDOT only on reconstruction, up to 1.0 % at 45 mph and below and 0.5 % above. Montana 4.4 wants a curve above 0.5 % [T].
- Drainage: K above 167 leaves a long flat spot at the top or bottom ([Montana][rd-mt4] [T], [TxDOT 4.8][rd-tx48] [Q]).
- Below an A of about 1.75 % a sag needs no sight-distance check (WSDOT note) [T].

### 1.11 Passing and decision sight distance

| V mph | 20 | 25 | 30 | 35 | 40 | 45 | 50 | 55 | 60 |
|---|---|---|---|---|---|---|---|---|---|
| Passing, ft ([WSDOT Ex. 1260-10][rd-w1260], [Montana Ex. 4-5][rd-mt4]) [T] | 400 | 450 | 500 | 550 | 600 | 700 | 800 | 900 | 1000 |
| K = S²/2800 (eye and object 3.5 ft) | 57 | 72 | 89 | 108 | 129 | 175 | 229 | 289 | 357 |

BC (TAC) prints much longer passing distances: 220 m at 30 km/h, 290 at 40, 350 at 50, 410 at 60, 490 at 70, 550 at 80, 610 at 90 ([table 510.D][rd-bc5]) [T]. They follow the older design method. Use the US table.

Decision sight distance for a stop on a rural road (manoeuvre A) is 220 ft at 30 mph to 610 ft at 60 mph (WSDOT Ex. 1260-13) [T]; only needed near junctions and lane drops.

### 1.12 Sight distance inside a curve

```
M = R (1 - cos(28.65° · S / R))        S = (R / 28.65°) · acos((R - M) / R)
```

R and M are measured from the **centre line of the inside lane** ([WSDOT Ex. 1260-8][rd-w1260]) [T]. The formula holds when the curve is longer than S. An object counts if it rises 2.0 ft or more above that lane's centre; up to 2.75 ft it may still be harmless and can be checked graphically.

Test values [C]: R = 450, S = 305 ft: M = 25.6 ft. R = 1200, S = 570 ft: M = 33.7 ft.

In a cut the slope itself is the obstacle. With lane 12 ft, shoulder 4 ft, ditch in-slope 4:1 down 1.5 ft over 6 ft and a cut slope of 2:1, the slope reaches 2 ft above the lane at 6 + 4 + 6 + 2·3.5 = 23 ft from the lane centre [C]. That is less than the 25.6 ft needed at 40 mph on R = 450 ft: **minimum-radius curves in cuts need a wider ditch or a bench.** The program should test this for every curve in cut.

On a crest inside a curve, WSDOT uses `L = A S²/(100 (√(2(h1-h0)) + √(2(h2-h0)))²)` with the obstacle height h0 up to 2.0 ft (1260.03(5)) [T].

### 1.13 Widening on curves

Total width of a two-lane, two-way road with 12 ft lanes, WB-67 truck ([WSDOT Ex. 1240-1][rd-w1240]) [T]:

| R centre line, ft | 3000 | 2999 | 2000 | 1000 | 800 | 600 | 500 | 400 | 350 | 300 | 250 | 200 | 150 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| W, ft | 24 | 25 | 26 | 27 | 28 | 29 | 30 | 31 | 32 | 33 | 35 | 37 | 41 |

Interpolate and round up to a full foot; 2 ft less with 11 ft lanes. Put the extra width inside or on both sides, never only outside. Taper 1:25 up to 6 ft of widening, 1:15 above. Forest roads use simple rules instead: 37/R for a lowboy and 18.6/R for a log truck, in metres ([FAO 3.1.2][rd-fao3]) [Q].

### 1.14 Lane and shoulder widths

| Source | Road, traffic | Lane ft | Shoulder ft | Mark |
|---|---|---|---|---|
| [WSDOT Ex. 1231-1][rd-w1231], [1239-1][rd-w1239] | state highway, 50 mph and above | 11 to 12 | 4 to 10 | [T] |
| | 40 and 45 mph | 11 to 12 | 4 to 8 | |
| | 35 mph and below | 10 to 12 | 2 to 8 | |
| [WSDOT local 42.5][rd-lag] | collector, 400 to 750 vehicles/day | 10 | 3 | [T] |
| | 751 to 1000 | 10 | 4 | |
| | 100 to 200 vehicles in the design hour | 11 | 6 | |
| | 201 and more in the design hour | 12 | 8 | |
| [Montana baseline][rd-mtb] | arterial | 12 | by traffic, see below | [T] |
| | major collector | 11 | by traffic | |
| | local, paved / gravel | 11 / 12 | 1 / 0 | |
| [North Carolina 1-1E][rd-nc] (AASHTO collector) | under 400: 40 mph and below / 45 to 50 / 55 and above | 9 / 10 / 11 | 2 | [T] |
| | 400 to 1500: below 45 mph / 45 and above | 10 / 11 | 5 | |
| | over 2000 | 12 | 8 | |
| [Iowa agricultural access][rd-ia] | under 400, 20 to 30 mph | 9 | 2 | [T] |

Montana shoulders on arterials off the national system and on collectors: 0 ft below 300 vehicles/day, 2 ft to 999, 4 ft to 1,999, 6 ft to 3,000, 8 ft above ([baseline guide][rd-mtb]) [T].

Suggested default for the Washington sites: 11 ft lanes and 4 ft shoulders. All WSDOT ranges allow it.

### 1.15 Clear zone

Distance in ft from the edge of the travelled way, by posted speed ([WSDOT Ex. 1600-3][rd-w1600]) [T], selected columns:

| Speed, vehicles/day | cut 3:1 | cut 4:1 | cut 6:1 | fill 4:1 | fill 5:1 | fill 6:1 | fill 10:1 |
|---|---|---|---|---|---|---|---|
| 35 mph and below | 10 | 10 | 10 | 10 | 10 | 10 | 10 |
| 40, 0 to 250 | 10 | 10 | 10 | 13 | 12 | 11 | 10 |
| 40, 801 to 2,000 | 12 | 12 | 12 | 16 | 15 | 14 | 12 |
| 40, over 6,000 | 15 | 15 | 15 | 19 | 18 | 17 | 15 |
| 45, 0 to 250 | 11 | 11 | 11 | 16 | 14 | 13 | 11 |
| 45, 801 to 2,000 | 13 | 13 | 14 | 20 | 17 | 16 | 14 |
| 50, 0 to 250 | 11 | 12 | 13 | 19 | 16 | 15 | 13 |
| 50, 801 to 2,000 | 14 | 15 | 17 | 24 | 20 | 18 | 17 |
| 50, over 6,000 | 17 | 18 | 20 | 29 | 24 | 22 | 20 |
| 55, 801 to 2,000 | 15 | 17 | 20 | 31 | 26 | 23 | 21 |
| 60, 0 to 250 | 13 | 16 | 18 | 30 | 25 | 23 | 20 |
| 60, 801 to 2,000 | 17 | 20 | 22 | 37 | 31 | 28 | 25 |
| 60, over 6,000 | 20 | 24 | 27 | 45 | 37 | 34 | 30 |

- The columns were assigned from the text layout; compare them with the printed page before coding.
- Fills steeper than 4:1 up to 3:1 can be crossed but not recovered on. The recovery area is the shoulder, plus the slope width, plus the greater of 10 ft and (clear zone minus shoulder) (Ex. 1600-4).
- Fills steeper than 3:1 are critical. On a mountain road, 1.5:1 or 2:1 fills will need a barrier: add a guardrail item to the cost (2.6).

### 1.16 Low-volume roads, hairpins, forest roads

Reduced values for new roads with little traffic:

| Source | V | SSD | K crest | R min | Mark |
|---|---|---|---|---|---|
| [Iowa I.M. 3.210][rd-ia], agricultural access, under 400 vehicles/day, from the AASHTO low-volume guide 2019 | 30 mph | 165 ft | 13 | 135 ft | [T] |
| | 20 mph | 95 ft | 5 | 75 ft | |
| normal values for comparison | 30 / 20 mph | 200 / 115 | 19 / 7 | 214 / 76 | table 1.1, 1.3 |

- K = S²/2158 gives 12.6 and 4.2, so the same formula was used and rounded up [C]. 135 ft is the normal 25 mph radius at 8 %: the relief equals 5 mph [C].
- WSDOT's local guidelines permit the AASHTO very-low-volume guide below 400 vehicles/day ([chapter 42][rd-lag]) [T].

Hairpins, only from forest-road practice ([FAO chapter 2][rd-fao2]) [Q]:

| Item | Value |
|---|---|
| Grade through the turn, on the axis | 6 to 8 % |
| Inside edge | 2 to 3 points steeper (8 % on the axis, 10.6 % inside in its example) |
| Least radius on the axis | 15 m (50 ft) |
| Ground slope at the site | at most 35 % |
| Superelevation | none below 20 mph; at most 6 % with snow |

The inside edge grade follows from geometry: `G_in = G R/(R - w/2)` [C]. No state manual with a hairpin rule was found. For a state highway, treat a hairpin as a curve with its own lower design speed: R = 110 m (361 ft) allows 35 mph at 6 or 8 %, not 40 mph (table 1.3a) [C].

## 2. Earthwork, volumes and costs

### 2.1 Cut and fill slopes

By height ([Montana baseline criteria][rd-mtb]) [T], horizontal to vertical:

| Slope | Height ft | Arterial and collector, level or rolling | mountainous | Local, level or rolling | mountainous |
|---|---|---|---|---|---|
| Cut | 0 to 5 | 5:1 | 5:1 | 4:1 | 4:1 |
| | 5 to 10 | 4:1 | 3:1 | 3:1 | 2:1 |
| | 10 to 15 | 3:1 | 2:1 | 2:1 | 1.5:1 |
| | over 15 | 2:1 | 1.5:1 | 1.5:1 | 1.5:1 |
| Fill | 0 to 10 | 6:1; collectors under 200 vehicles in the design hour 4:1 | same | 4:1 | 4:1 |
| | 10 to 20 | 4:1; the same collectors 3:1 | same | 3:1 | 3:1 |
| | 20 to 30 | 3:1 | 3:1 | 1.5:1 | 1.5:1 |
| | over 30 | 2:1 | 2:1 | 1.5:1 to 2:1, cell unclear | same |

**This table makes the cut area jump** when the height passes a class limit, because the whole slope changes. That breaks the convexity that section 5.3 needs and creates false local minima. Either blend the slope linearly between classes, or choose one slope per section by terrain and check the table afterwards [C].

Other rules:

| Source | Rule | Mark |
|---|---|---|
| [WSDOT 1239.03][rd-w1239] | side slopes 4:1 or flatter preferred; 3:1 to 4:1 can be crossed but not recovered on; ditch slopes steeper than 2:1 need approval | [T] |
| [BC 510][rd-bc5] | fill 2:1; in mountains 1.5:1 above 3 m, 1.25:1 with rock; earth cut 1.5:1 at most | [T] |
| [South Carolina 14.3-A][rd-sc] | cut 2:1; fill 6:1 to 5 ft, 4:1 to 10 ft, 2:1 above | [T] |
| [FAO 3.2][rd-fao3] | common earth fill at most 1.5:1; fill and ground slope should differ by at least 7°; full bench in ground steeper than 50 to 55 % | [Q] |

**The last rule matters most here.** SR 20 lies on ground of 70 to 90 % (section 4.7). A 1.5:1 fill (67 %) never meets such ground: the search must switch to full bench, wall or bridge, and must not return an endless fill [C].

By material ([WSDOT Geotechnical Design Manual 10.3 and 10.5][rd-gdm]) [T]:

| Material | Cut slope |
|---|---|
| Alluvial sand and gravel | 1.5:1 to 2:1 |
| Cohesive till or colluvium | 2:1 or flatter |
| Glacially consolidated granular soil | 1:1 to 1.75:1, steeper only to about 20 ft |
| Overconsolidated clay | 4:1 to 6:1 |
| Loess, silty / clayey | 0.25:1 / 2.5:1; above 30 ft with benches 10 to 15 ft wide every 20 ft or so |

Rock, by type ([FAO table 19][rd-fao3]) [Q]: massive igneous 0.25:1, fractured 0.5:1; bedded sandstone and shale 0.5:1 to 0.75:1; claystone and siltstone 0.75:1 to 1:1.

Rock cut with a catch ditch of width W ([WSDOT Ex. 1239-8, design A][rd-w1239]) [T]:

| Height ft | near vertical | 0.25:1 to 0.5:1 |
|---|---|---|
| under 20 | treat as a normal slope | same |
| 20 to 30 | 12 ft | 12 ft |
| 30 to 60 | 15 ft | 15 ft |
| 60 to 100 | 20 ft | 20 ft |
| over 100 | 20 ft | 25 ft |

Benches in rock are at least 20 ft wide.

### 2.2 Ditches

Montana: 6:1 in-slope over 10 ft, collectors with little traffic 4:1 over 6 ft, 10 ft flat bottom sloping 20:1 towards the cut; local roads a V-ditch [T]. That is wide: 20 ft on each side in cut. WSDOT local guidelines: 4:1 in-slope [T]. For mountain sites a V-ditch 4:1 / cut slope with 1.5 ft depth is a usable default; the depth is a choice, not a clause.

### 2.3 Swell and shrinkage

[WSDOT Geotechnical Design Manual, table 10-1][rd-gdm] (which credits Alaska DOT 1983) [T]. Weights in lb/ft³.

| Material | in place | swell % | loose | shrink (-) or swell (+) % | compacted | κ = in place / compacted [C] |
|---|---|---|---|---|---|---|
| Sand | 114 | 5 | 109 | -11 | 129 | 0.88 |
| Sandy gravel | 131 | 5 | 124 | -7 | 141 | 0.93 |
| Silt | 107 | 35 | 79 | -17 | 129 | 0.83 |
| Loess | 91 | 35 | 67 | -25 | 120 | 0.76 |
| Rock/earth 75/25 | 153 | 25 | 122 | +12 | 136 | 1.12 |
| Rock/earth 50/50 | 139 | 29 | 108 | -5 | 146 | 0.95 |
| Rock/earth 25/75 | 125 | 26 | 99 | -8 | 136 | 0.92 |
| Granite | 168 | 72 | 98 | +28 | 131 | 1.28 |
| Limestone | 162 | 63 | 100 | +31 | 124 | 1.31 |
| Sandstone | 151 | 61 | 94 | +29 | 117 | 1.29 |
| Shale | 165 | 40 | 118 | +25 | 132 | 1.25 |
| Siltstone | 139 | 45 | 96 | +9 | 127 | 1.09 |

Use κ to turn cut (bank volume) into fill (compacted volume). Trucks carry loose volume. The Federal Lands guide says such factors vary by about a third ([search extract][rd-fl]) [X], so show the balance for a low and a high κ. FAO uses 1.3 to 1.4 for rock and 0.7 to 0.8 for common earth ([3.2.2][rd-fao3]) [Q]. A Montana worked example uses 20 % shrink [T].

### 2.4 Volumes

```
average end area   V = L (A1 + A2) / 2
prismoidal         V = L (A1 + 4 Am + A2) / 6        Am = area of the real middle section
one area is zero   V = L A / 3                       (average end area gives 50 % too much)
on a curve         dV = A (1 - κ c) ds               c = offset of the centroid of A, positive left; κ > 0 left turn
```

Sources: the first three in [Fundamentals of Transportation 7.3][rd-lib] (CC BY-SA 4.0) [Q]; the curve term is Pappus' theorem [C]. For a centroid 10 m outside the axis on R = 110 m it adds 9 %, which matters at a hairpin.

- Montana prefers average end area, with the curve correction switched off ([earthwork procedure][rd-ewk]) [T]. A Federal Lands office wants it on ([search extract][rd-fl]) [X]. Print which one was used, or a comparison with Civil 3D will not match.
- For close stations (5 to 10 m) and areas taken from the terrain model, the prismoidal and the end-area result agree well; always add a station where cut or fill begins or ends [C].
- Sections are perpendicular to the axis. When the half width exceeds R, sections cross on the inside of the turn and count earth twice [C]. Clip at the centre of curvature and report it.

### 2.5 Mass haul

```
M(i+1) = M(i) + κ_i C_i - F_i        rising = cut, falling = fill, level crossing = balanced
haul   = ∫ |M(s) - balance line| ds  (volume × distance)
average haul = haul area / volume moved
```

Free haul is the distance included in the excavation price; overhaul is the volume moved farther, times the extra distance between the centres of gravity ([UGPTI course 2011][rd-ug]) [T]. In that course the free haul equals the average haul of the project (its example: 232,536 yd³·stations / 18,867 yd³ = 12.33 stations). A Los Angeles manual sets it at 1,000 ft ([extract][rd-la]) [X].

**WSDOT's pay item is "Roadway Excavation Incl. Haul"** ([bid reports][rd-b1]) [T]: haul has no price of its own there. The program should still price haul, otherwise nothing keeps the balance local. Usable rates per class, from a published optimisation study (section 5.3): loading 0 / 0.6 / 2.6 $/m³ and 0.008 / 0.004 / 0.002 $/m³ per metre for dozer, scraper and truck. They are old and not regional; expose them as inputs.

### 2.6 Unit costs

**Real bids in Washington** ([WSDOT bid check reports][rd-b1]) [T], engineer's estimate, then the bids:

| Contract | Roadway excavation incl. haul, $/yd³ | Crushed base, $/ton | Hot mix asphalt, $/ton |
|---|---|---|---|
| [US 97 Lateral A, June 2025][rd-b1] | 19,250 yd³: 20; 17 to 44, low bidder 22 | 45; 30 to 50 | 150; 105 to 149 |
| [SR 17 Cunningham Rd, Feb 2026][rd-b2] | 1,805 yd³: 50; 16 to 48, low bidder 25 | 35; 27 to 41 | 145; 108 to 158 |
| [Eastern Region chip seal, Apr 2026][rd-b3] | 1,360 yd³: 80; 27 to 70, low bidder 37 | 55; 23 to 65 | 120; 135 to 175 |
| [SR 510, 702, 507, Feb 2026][rd-b4] | 3,130 yd³: 40; 58 to 90, low bidder 85 | 35; 46 to 85 | 175; 115 to 160 |
| [SR 112, June 2025][rd-b5] | 2,120 yd³: 101; 49 to 74, low bidder 74 | 55; 49 to 70 | 191; 215 to 252 |

These are small jobs. A new road moves far more, and large quantities are cheaper:

| Item | Price | Quantity, year | Source |
|---|---|---|---|
| Unclassified excavation | 8.17 $/yd³ | 1,346,735 yd³, Montana 2025 | [average prices][rd-mtp] [T] |
| Embankment in place | 11.50 $/yd³ | Montana 2025 | same |
| Borrow | 14.30 $/yd³ | Montana 2025 | same |
| Borrow | 11.12 $/yd³ | 1,114,298 yd³, Nebraska 2025 | [average prices][rd-neb] [T] |
| Roadway excavation | 13.21 $/yd³ (5.47 in 2012) | 2,989,630 yd³, Texas, one month, Aug 2026 | [cost index][rd-hci] [T] |
| Excavation | 17.12 $/yd³ | Arkansas 2025 | [X] |
| Crushed aggregate course | 45.38 $/yd³ | Montana 2025 | same [T] |
| Asphalt mix 3/4 in / 1/2 in, without binder | 45.95 / 61.57 $/ton | Montana 2025 | same |
| Binder | 629 to 641 $/ton | Montana 2025 | same |
| Clearing | 2,812 $/acre | Montana 2025 | same |
| Guardrail | 27.92 $/ft | Montana 2025 | same |
| Culvert pipe 24 in | 136 to 202 $/ft | Montana 2025 | same |

**Structures** ([WSDOT Bridge Design Manual, appendix 12.3-A1 and A2][rd-bdm], updated April 2025; with mobilisation, without tax, engineering, contingency) [T]:

| Item | low | median | high |
|---|---|---|---|
| Prestressed girder bridge, 50 to 205 ft, $/ft² of deck | 300 | 350 | 400 |
| same, dry site with spread footings | 250 | 300 | 350 |
| Concrete box girder, 50 to 200 ft | 325 | 375 to 400 | 450 |
| Flat slab, 20 to 60 ft | 300 | 325 | 350 |
| Steel girder, 60 to 400 ft | 350 | 400 | 400 |
| Steel box / truss / arch | | 400 / 450 / 500 | |
| Reinforced concrete wall, $/ft² of face | 70 | 90 | 110 |
| Reinforced earth wall, concrete face | 40 | 60 | 80 |
| Soil nail wall | 120 | 150 | 180 |
| Soldier pile wall / with tiebacks | 125 / 175 | 150 / 200 | 170 / 250 |
| Structure excavation, earth, $/yd³ | 20 | | 45 |
| Structure excavation, rock, $/yd³ | 150 | | 300 |

Deck area is full width times the length between backs of pavement seats.

**Tunnel**, two lanes in hard rock, 5,408 ft ([NCDOT feasibility study, May 2020, appendix C][rd-nct]) [T]: 30,100 $/ft of base cost; 44,247 $/ft with overhead, profit and contingency [C]; class 4 estimate, -30 % to +50 %. Yearly operation about 4 million $. In 2026 prices it is higher.

**Suggested starting values for Washington 2026** (own choice from the tables, not a source): excavation in soil 20 $/yd³, in rock 60 $/yd³ (no road price found; the structure price of 150 to 300 is an upper bound), embankment 5, waste 8, borrow 20 $/yd³, base 40 $/ton, asphalt 120 $/ton, guardrail 40 $/ft, bridge 350 $/ft², tunnel 60,000 $/ft. Print them with the result and let the user change them.

## 3. LandXML 1.2

How this was checked. landxml.org reset every connection on 2026-12-23, so the XSD was read from a public mirror ([XSD mirror][lx-xsd], 221 008 characters, header date 7/29/2008). The fetch tool answers through a small model, not raw text. The core elements were therefore compared with the LandXML 1.2 subset schema printed in the Japanese J-LandXML 1.8 standard, which was read as plain text ([J-LandXML 1.8, pp. 113-132][lx-jland]), and some elements with a second mirror ([mirror 2][lx-xsd2]). Conventions were tested by computation on files exported by Civil 3D, OpenRoads and 12d. "Computed" below means that test.

### 3.0 Decisions for the writer

| Topic | Do this |
|---|---|
| Version | 1.2, namespace `http://www.landxml.org/schema/LandXML-1.2` |
| Points | `northing easting [elevation]`, separated by spaces, always |
| `dir`, `dirStart`, `dirEnd` | Leave out. All are optional, and products disagree with the schema (3.4) |
| `Spiral/@constant` | Leave out. Optional, undocumented, not written by Civil 3D, OpenRoads or 12d |
| Infinite radius | The exact text `INF` |
| Vertical curves | `ParaCurve` for symmetrical, `UnsymParaCurve` otherwise. Avoid `CircCurve` |
| Stations | One basis everywhere: `Alignment/@staStart` plus distance along the line |
| Superelevation | Write it for Civil 3D. Also write the OpenRoads CSV, because OpenRoads does not document LandXML for this |
| Cross sections | Optional extra. Do not expect Civil 3D or OpenRoads to import them |
| Joints | Write the same text for the end of one element and the start of the next, 8 decimals in metres |
| Tests | XSD validation plus own semantic checks. The XSD accepts many broken files (3.10) |

### 3.1 Root, units, coordinate system

`LandXML` is one `xs:choice maxOccurs="unbounded"`, so the child order is free ([XSD mirror][lx-xsd]). Civil 3D writes Units, CoordinateSystem, Project, Application, Alignments, Surfaces ([Civil 3D 2027 file][lx-essen]); copy that order.

| Element | Required attributes | Useful optional attributes |
|---|---|---|
| `LandXML` | `date` (xs:date), `time` (xs:time), `version` (string) | `language`, `readOnly` (boolean), `LandXMLId`, `crc` |
| `Units` | none; exactly one of `Metric`, `Imperial` | |
| `Metric`, `Imperial` | `areaUnit`, `linearUnit`, `volumeUnit`, `temperatureUnit`, `pressureUnit` | `diameterUnit`, `widthUnit`, `heightUnit`, `velocityUnit`, `flowUnit`, `angularUnit`, `directionUnit`, `latLongAngularUnit`, `elevationUnit` |
| `CoordinateSystem` | none | `name`, `desc`, `epsgCode`, `ogcWktCode`, `horizontalDatum`, `verticalDatum`, `horizontalCoordinateSystemName`, `verticalCoordinateSystemName`, `fileLocation`, `rotationAngle` |
| `Project` | `name` | `desc`, `state` |
| `Application` | `name` | `desc`, `manufacturer`, `version`, `manufacturerURL`, `timeStamp` (xs:dateTime); child `Author` (`createdBy`, `company`, ...) |

Source for the table: [XSD mirror][lx-xsd]. The namespace is needed because of the schema's target namespace. `xsi:schemaLocation` is not declared by the schema and is only a hint, but both vendors write it ([Civil 3D][lx-essen], [OpenRoads][lx-ord-spi]).

Allowed values ([XSD mirror][lx-xsd]):

| Attribute | Metric | Imperial |
|---|---|---|
| `linearUnit` | millimeter, centimeter, meter, kilometer | foot, USSurveyFoot, inch, mile |
| `areaUnit` | hectare, squareMeter, squareMillimeter, squareCentimeter | acre, squareFoot, squareInch, squareMiles |
| `volumeUnit` | cubicMeter, liter, hectareMeter | US_gallon, IMP_gallon, cubicInch, cubicFeet, cubicYard, acreFeet |
| `temperatureUnit` | celsius, kelvin | fahrenheit, kelvin |
| `pressureUnit` | HPA, milliBars, mmHG, millimeterHG | inchHG, inHG |
| `angularUnit`, `directionUnit` | radians (default), grads, decimal degrees, decimal dd.mm.ss | same |

- `decimal dd.mm.ss` is packed: 45°30'25" is `45.3025` ([J-LandXML p. 123][lx-jland]). Use `decimal degrees`, and set both attributes, because the default is radians.
- `foot` is the international foot. The US survey foot differs by 2 ppm, which is 3.44 ft at a coordinate of 1 721 443 ft (computed).
- `epsgCode` is a plain string. The Civil 3D file has `25832` without a prefix ([Civil 3D file][lx-essen]).

### 3.2 Alignment and horizontal geometry

`Alignments` holds `Alignment` (1..n, unique `name`). `Alignment` requires `name`, `length`, `staStart`; optional `desc`, `oID`, `state`. Its children are an unbounded choice: `CoordGeom` (or `Start`, `AlignPIs`, `Cant`), `StaEquation`, `Profile`, `CrossSects` (0..1), `Superelevation`, `Feature` ([XSD mirror][lx-xsd]). `CoordGeom` lists `Line`, `Curve`, `Spiral`, `IrregularLine`, `Chain` in travel order.

| Element | Children | Required | Optional |
|---|---|---|---|
| `Line` | sequence `Start`, `End` | none | `length`, `dir`, `staStart`, `name`, `desc`, `state`, `oID`, `note` |
| `Curve` | choice, minOccurs 3: `Start`, `Center`, `End`, `PI` | `rot` | `radius`, `length`, `chord`, `crvType` (arc, chord), `delta`, `dirStart`, `dirEnd`, `external`, `midOrd`, `tangent`, `staStart`, `name`, `desc`, `state`, `oID`, `note` |
| `Spiral` | exactly 3 of `Start`, `PI`, `End` | `length`, `radiusStart`, `radiusEnd`, `rot`, `spiType` | `chord`, `constant`, `theta`, `totalX`, `totalY`, `tanLong`, `tanShort`, `dirStart`, `dirEnd`, `staStart`, `name`, `desc`, `state`, `oID` |

Source: [XSD mirror][lx-xsd]; required attributes and child groups match [J-LandXML pp. 118-120][lx-jland] (that subset has no `Curve/PI`). All lengths, radii and stations are `xs:double`; `delta` and `theta` use `angularUnit`.

- `rot` is `cw` or `ccw`: the sense of travel from Start to End seen on the map. `cw` is a right-hand curve. Computed on a [Civil 3D][lx-essen] and an [OpenRoads][lx-ord-ramps] arc.
- `spiType`: biquadratic, bloss, **clothoid**, cosine, cubic, sinusoid, revBiquadratic, revBloss, revCosine, revSinusoid, sineHalfWave, biquadraticParabola, cubicParabola, japaneseCubic, radioid, weinerBogen ([XSD mirror][lx-xsd]). The spelling `weinerBogen` is the schema's.
- `INF` is the XML Schema text for infinity in `xs:double`. `Infinity` is rejected by the Java validator but accepted by .NET (tested), so check for it yourself.
- `Spiral/PI` is the point where the start tangent meets the end tangent. Clothoids integrated from Start along Start-PI hit the written End within 1e-9 m in [Civil 3D][lx-c3d-spi] and [OpenRoads][lx-ord-spi] files and 1.3e-5 m in a 6-decimal [12d file][lx-12d] (computed).
- Spiral with two finite radii: allowed, and both vendors write it ([Civil 3D][lx-c3d-spi], [OpenRoads][lx-ord-spi]).
- Civil 3D's extra values (computed): `theta` = L/2 · (1/R1 + 1/R2), in `angularUnit`; `totalX` along the tangent at the flat end, `totalY` the offset; `tanLong` is always the flat-end tangent, for entry and exit spirals alike.
- `constant`: the schema gives no meaning. No spiral read from [Civil 3D][lx-c3d-spi], [OpenRoads][lx-ord-spi] or [12d][lx-12d] has it. One open-source writer uses A = sqrt(R·L) ([civil-mcp source][lx-mcp-src]). J-LandXML ignores it and stores A as a `Property`, falling back to L and R ([p. 62][lx-jland]). So A is likely, not proven. Leave it out.

### 3.3 Point order

The `Point` type is a list of doubles that the schema describes as northing, easting, then optional elevation; `Start`, `End`, `Center`, `PI` and the surface `P` all use it ([XSD mirror][lx-xsd], [J-LandXML p. 118][lx-jland]). The exported files confirm it: the Civil 3D UTM 32N file starts at `5702500. 366450.` ([file][lx-essen]). The XSD cannot detect a swap (tested).

### 3.4 Direction of `dir`: schema and products disagree

- The schema says angles run counter-clockwise from east, and directions are "measured counter-clockwise from 0 degrees = north" ([XSD mirror][lx-xsd], `Units`).
- Autodesk's help describes exported directions as azimuths ([Export tab][lx-c3d-exp]).
- The files say something else. `dir` recomputed from the coordinates:

| File | `dir` | From east, ccw | From north, cw | From north, ccw |
|---|---|---|---|---|
| [Civil 3D 2027][lx-essen] | 214.99202 | **214.99202** | 235.00798 | 124.99202 |
| [Civil 3D 2023][lx-mac] | 285.13462 | **285.13462** | 164.86538 | 195.13462 |
| [OpenRoads 10.12][lx-ord-spi] | 5.91810 rad = 339.08237 | **339.08237** | 110.91763 | 249.08237 |
| [OpenRoads 26][lx-ord-ramps] | 4.62198 rad = 264.82022 | **264.82022** | 185.17978 | 174.82022 |
| [OpenRail 23][lx-ord-ex2] | 0.81897 rad = 46.92360 | **46.92360** | 43.07640 | 316.92360 |
| [3D-Win, InfraModel][lx-im-m3] | 372.17557 gon = 334.95801 | 64.95801 | 25.04199 | **334.95801** |

Autodesk and Bentley use counter-clockwise from east in every file checked. The Finnish file follows the schema text. Whether an importer uses `dir` at all is unverified. Omit it; if a customer needs it, write counter-clockwise from east.

### 3.5 Profile

| Element | Content (text) | Attributes |
|---|---|---|
| `Profile` | children `ProfSurf`, `ProfAlign` (0..n each) | `name`, `desc`, `staStart`, `state`, all optional |
| `ProfSurf` | `PntList2D` (1..n): `sta elev sta elev ...`; a gap is a new list | `name` required |
| `ProfAlign` | any mix of the four below, in station order | `name` required |
| `PVI` | `station elevation`, exactly 2 numbers | `desc` |
| `ParaCurve` | `station elevation` of the PVI | `length` required (full horizontal length) |
| `UnsymParaCurve` | same | `lengthIn`, `lengthOut` required |
| `CircCurve` | same | `length`, `radius` required |

Source: [XSD mirror][lx-xsd]. The first and last points are `PVI`. Stations include the start station: an OpenRoads alignment with `staStart` 298.134 has its first PVI at 300 ([file][lx-ord-spi]).

### 3.6 Superelevation

Children hold **text**, not attributes. The only attributes of `Superelevation` are `staStart` and `staEnd`, both optional ([XSD mirror][lx-xsd], [J-LandXML pp. 128-129][lx-jland]). Write one element per curve.

| Child | Meaning | Type |
|---|---|---|
| `BeginRunoutSta` | entry A: normal crown ends, outer lane starts to rotate | station |
| `BeginRunoffSta` | entry B: outer lane level | station |
| `FullSuperSta` | entry E: full superelevation begins | station |
| `FullSuperelev` | full rate, **percent** (`6.0` for 6 %) | slope |
| `RunoffSta` | exit E: full superelevation ends | station |
| `StartofRunoutSta` | exit B: outer lane level again | station |
| `EndofRunoutSta` | exit A: normal crown restored | station |
| `AdverseSE` | `non-adverse` or `adverse` | enum |

Meanings from [mirror 2][lx-xsd2]; an example with the same order is on [J-LandXML p. 66][lx-jland].

- Mind the irregular names: `StartofRunoutSta`, `EndofRunoutSta`, `FullSuperelev`.
- `staStart`/`staEnd` are the limits of the circular arc in the Civil 3D file, with the start station included ([file][lx-c3d-spi]; the first pair equals the first arc). J-LandXML defines them as start and end of the full rate ([p. 65][lx-jland]).
- Sign of `FullSuperelev`: the schema is silent. J-LandXML: down to the right is positive, down to the left negative ([p. 68][lx-jland]). An open-source reader reports negative rates for all left-hand curves in the Civil 3D exports its author examined ([source][lx-ake-se], second-hand). So write `+` for `cw`, `-` for `ccw`. Test this in Civil 3D.
- Civil 3D writes empty `Superelevation` elements when no rates were computed ([file][lx-c3d-spi]). A reader must accept that.
- There is no field for normal crown, pivot or lane widths. Two different corridors can give the same block.

### 3.7 Cross sections

`CrossSects` (unique `CrossSect/@sta`) > `CrossSect` (`sta` required; `name`, `angleSkew`, `areaCut`, `areaFill`, ...) > `CrossSectSurf` (0..n, `name` required, `PntList2D`), **then** `DesignCrossSectSurf` (0..n; `name`, `side` right/left/both, `closedArea`, `material`, `typicalThickness`, `typicalWidth`, `area`, `volume`) > `CrossSectPnt` ([XSD mirror][lx-xsd]). This order is a sequence and is enforced.

- Offsets are positive to the right ([XSD mirror][lx-xsd]). `CrossSectPnt/@dataFormat` is `Offset Elevation` (default) or `Slope Distance`.
- Heights are ambiguous. The schema text speaks of offset elevations from the centreline, but Civil 3D writes absolute ground levels in `CrossSectSurf` (`-20. 75.34`, [file][lx-essen]) and values near zero in `DesignCrossSectSurf` ([file][lx-c3d-des]). State your choice in `desc`.

```xml
<CrossSect sta="1200." name="1+200.00">
  <CrossSectSurf name="EG"><PntList2D>-10. 101.35 0. 101.6 10. 101.8</PntList2D></CrossSectSurf>
  <DesignCrossSectSurf name="Pave1" side="right" closedArea="true">
    <CrossSectPnt code="Crown">0. 0.</CrossSectPnt> <CrossSectPnt code="ETW">3.6 -0.216</CrossSectPnt>
    <CrossSectPnt code="ETW_SubBase">3.6 -0.416</CrossSectPnt> <CrossSectPnt code="Crown_SubBase">0. -0.2</CrossSectPnt>
    <CrossSectPnt code="Crown">0. 0.</CrossSectPnt>
  </DesignCrossSectSurf>
</CrossSect>
```

Names and codes follow the [Civil 3D file][lx-c3d-des]; the numbers are invented (6 % down to the right).

### 3.8 Surface (TIN)

`Surfaces` > `Surface` (`name` required, unique) > `Definition` (`surfType` required: `TIN` or `grid`; optional `area2DSurf`, `area3DSurf`, `elevMin`, `elevMax`) > `Pnts` (3 or more `P`) then `Faces` (1..n) > `F`. `SourceData` may hold `Boundaries`, `Breaklines` and so on ([XSD mirror][lx-xsd]).

- `P/@id`: positive integer, required, unique per surface. Text is northing, easting, elevation. Ids need not start at 1; a Civil 3D file starts at 2 ([file][lx-essen]).
- `F` text: three `P` **ids**, not positions in the list. The schema does not state a winding order; write counter-clockwise seen from above.
- `F/@i="1"`: the face belongs to the triangulation but is invisible.
- `F/@n`: neighbours of the edges 1-2, 2-3, 3-1, as **face positions counted from 1** in `Faces`; `0` means no neighbour. Optional; OpenRoads leaves it out ([file][lx-ord-tin]).
- `F/@b`: bit mask of breakline edges (1, 2, 4), typed `positiveInteger`, so omit it instead of writing 0.

### 3.9 Import behaviour and pitfalls

What each product reads:

| Data | Civil 3D | OpenRoads Designer |
|---|---|---|
| Lines, arcs, spirals | yes ([supported data][lx-c3d-sup]) | yes, Geometry > Import/Export > Import Geometry, XML ([help][lx-ord-imp], [Oregon DOT guide][lx-odot]) |
| Profiles | yes: PVI, parabolic, asymmetric, circular ([same][lx-c3d-sup]) | yes, all profiles in the file ([Oregon DOT guide][lx-odot]) |
| Superelevation | listed for import and export ([same][lx-c3d-sup]) | not mentioned for LandXML; the documented import is CSV ([help][lx-ord-se]) |
| Cross sections | not listed for import ([same][lx-c3d-sup]) | nothing found |
| TIN | yes, with or without faces ([Import tab][lx-c3d-imp]) | yes, terrain import; a file may hold several terrains ([help][lx-ord-ter]) |
| Station equations | yes, for display and reports ([supported data][lx-c3d-sup]) | yes; a round-trip naming defect is listed as fixed in 2023 ([fix list][lx-ord-fix23]) |

OpenRoads superelevation CSV header: `SuperelevationLane,Station,CrossSlope,PivotAbout,PointType,TransitionType,NonLinearCurveLength`; the first four are required and the slope is a ratio (`-0.02`), not a percentage ([help][lx-ord-se]).

Pitfalls (**forum** = user report; Autodesk's forum refused automated reading with 403, so those lines rest on search-engine extracts):

1. **Foot type.** Civil 3D converts file units to drawing units and takes the foot type from the drawing settings ([unit help][lx-c3d-unit]). Forum: shifted and scaled imports came from mismatched foot settings ([thread][lx-f-scale]). Write `USSurveyFoot` or `foot` deliberately, never by default.
2. **No reprojection.** Civil 3D applies only its translate and rotate settings on import ([unit help][lx-c3d-unit]).
3. **Spirals are fixed.** With "Fixed Only" and with "Floating Off the First Element", spirals stay fixed entities ([Import tab][lx-c3d-imp]). Expect correct geometry, not an editable design.
4. **Only clothoids are safe.** Trimble Business Center reports or drops alignments with other spirals, with gaps, or with components out of order ([TBC help][lx-tbc]).
5. **Gaps.** OpenRoads tolerates gaps and overlaps; TBC refused two such alignments (forum: [TBC community][lx-f-gap]). Civil 3D's IFC export also fails on gaps, according to an [Autodesk article][lx-c3d-ifcgap] (search extract).
6. **Precision.** Forum: one user needed 7 decimals before Civil 3D imported an alignment correctly ([thread][lx-f-prec]). Rounding to 3 decimals can turn a 1 m line by up to 0.08° (computed).
7. **`CircCurve/@radius` sign.** Forum: Civil 3D wants a positive radius and imports a negative one as straight ([same thread][lx-f-prec]). InfraModel files do use negative radii for crests ([example][lx-im-y10]). `ParaCurve` avoids the problem.
8. **Missing `rot`.** Forum: Civil 3D feature-line exports omit `rot`, which breaks other readers ([thread][lx-f-rot]). It is required; always write it.
9. **Profile longer than the alignment.** Civil 3D itself exports PVIs outside the alignment (-5 to 520 on 0 to 500.25, [file][lx-essen]). Trimble Quantm stretches a profile of another length to fit ([help][lx-quantm]). Clip the profile to the alignment.
10. **TIN without faces.** Civil 3D's Quick Import takes points only and may triangulate differently; Full Import keeps the faces ([Import tab][lx-c3d-imp]). Tell users to choose Full.
11. **Superelevation from Civil 3D to OpenRoads.** Forum: the translator could not convert it; the advice was CSV ([Bentley thread][lx-f-se], search extract).
12. **Stationing.** civil-mcp cites a Bentley article saying elements restart at station 0 when no station is stored, and writes `staStart` on every element ([notes][lx-mcp-doc]; the article itself did not load). It costs nothing; do the same.
13. **Version.** Civil 3D reads 1.0, 1.1 and 1.2 ([help][lx-c3d-about]); Bentley exports 1.0 to 2.0 with 1.2 as default ([help][lx-ord-exp]). No source was found that advises 1.1. Use 1.2.

### 3.10 What XSD validation does and does not catch

Tested on variants of the document in 3.13 with .NET and Java, against the extended subset schema described there, not the complete XSD:

| Defect | Result |
|---|---|
| missing `rot`; `Spiral` without `PI`; `PVI` with 3 numbers | rejected |
| no `Units`; `Curve` without `Center` or without any child; empty `Superelevation` | **accepted** |
| northing and easting swapped; face pointing to a missing `P` | **accepted** |
| duplicate `P/@id` | **accepted**: the uniqueness rules use unprefixed names, so they match nothing |

Write a second checker: units present, joints equal, tangents continuous, clothoid integration reaches `End`, stations add up, profile inside the alignment, face ids exist.

### 3.11 Licence of the schema

- Neither mirror contains a copyright or licence notice ([mirror 1][lx-xsd], [mirror 2][lx-xsd2]). The site's own terms could not be read.
- The maintainer of mirror 1 also found no licence and calls the copy "downloaded under fair use" ([origin note][lx-origin]).
- Others bundle it anyway: an MS-PL project ([LinqToXsdCore][lx-linq]) and an Apache-2.0 project that validates against it in CI ([civil-mcp][lx-mcp-doc]).
- Verdict: no permission was found, so do **not** put the XSD in an MIT/Apache repository as if it were covered by that licence. Take its path from an environment variable, skip the test if it is missing, and name the official URL in the README. Not legal advice.

### 3.12 Reusable example files

| File | Licence | Contents |
|---|---|---|
| [12DExample.xml][lx-12d] (9.6 kB, UTF-16) | [MIT][lx-rg-lic] | 12d export: 4 spirals, arcs, 6 `ParaCurve`; no superelevation, no TIN. Best small fixture |
| [OpenRoadSpiralDoubleRadius.xml][lx-ord-spi] (15 kB) | same | OpenRoads: spirals (also double radius), 6 `ParaCurve` |
| [C3DSpiralDoubleRadius.xml][lx-c3d-spi] (462 kB) | same | The same alignment from Civil 3D, empty `Superelevation` |
| [OpenRoadTin.xml][lx-ord-tin] (1.4 MB) | same | OpenRoads TIN, US survey feet |
| [840 choice ramps.xml][lx-ord-ramps] (5.6 kB) | [MIT][lx-vc-lic] | OpenRoads 26: lines and arcs only |
| [ID49_Essen.xml][lx-essen] (6.6 MB) | [MIT][lx-essen-lic] | Civil 3D 2027: line-arc-line, PVIs, cross sections, large TIN |
| [M3_RS-CL.tg.xml][lx-im-m3] | [CC BY 4.0][lx-im-lic] | InfraModel namespace, `CircCurve`, no spirals |

The MIT repositories do not say who made the original project files, so the right to relicense them is unverified. No file was found with spirals, `ParaCurve`, filled `Superelevation` and a TIN together. Recommendation: write the fixtures by hand (start with 3.13), and use the 12d and OpenRoads files only for reader tests, with attribution.

### 3.13 Minimal complete document

Right-hand curve, R 300 m, spirals 60 m, arc 120 m, tangents 100 m; grades +3 % and -2 %, Lv 120 m; full rate 6 %, runoff 60 m, runout 20 m (normal crown 2 %).

```xml
<?xml version="1.0" encoding="UTF-8"?>
<LandXML xmlns="http://www.landxml.org/schema/LandXML-1.2"
         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
         xsi:schemaLocation="http://www.landxml.org/schema/LandXML-1.2 http://www.landxml.org/schema/LandXML-1.2/LandXML-1.2.xsd"
         version="1.2" date="2026-12-23" time="12:00:00" language="English" readOnly="false">
  <Units>
    <Metric areaUnit="squareMeter" linearUnit="meter" volumeUnit="cubicMeter"
            temperatureUnit="celsius" pressureUnit="milliBars" angularUnit="decimal degrees" directionUnit="decimal degrees"/>
  </Units>
  <CoordinateSystem name="ETRS89 / UTM zone 32N" epsgCode="25832"/>
  <Project name="minimal"/>
  <Application name="example-writer" version="0.1"/>
  <Alignments>
    <Alignment name="CL" length="440.00000000" staStart="1000.00000000">
      <CoordGeom>
        <Line length="100.00000000" staStart="1000.00000000">
          <Start>5300000.00000000 500000.00000000</Start> <End>5300050.00000000 500086.60254038</End>
        </Line>
        <Spiral spiType="clothoid" rot="cw" length="60.00000000" radiusStart="INF" radiusEnd="300.00000000"
                theta="5.7295779513" totalX="59.94002777" totalY="1.99857188" tanLong="40.02097246" tanShort="20.01906726" staStart="1100.00000000">
          <Start>5300050.00000000 500086.60254038</Start> <PI>5300070.01048623 500121.26171921</PI>
          <End>5300078.23919986 500139.51141307</End>
        </Spiral>
        <Curve rot="cw" crvType="arc" radius="300.00000000" length="120.00000000" delta="22.9183118052"
               chord="119.20159848" staStart="1160.00000000">
          <Start>5300078.23919986 500139.51141307</Start> <Center>5299804.75452217 500262.82455538</Center>
          <End>5300104.67099071 500255.74557979</End> <PI>5300103.23601132 500194.94950180</PI>
        </Curve>
        <Spiral spiType="clothoid" rot="cw" length="60.00000000" radiusStart="300.00000000" radiusEnd="INF"
                theta="5.7295779513" totalX="59.94002777" totalY="1.99857188" tanLong="40.02097246" tanShort="20.01906726" staStart="1280.00000000">
          <Start>5300104.67099071 500255.74557979</Start> <PI>5300105.14337234 500275.75907298</PI>
          <End>5300102.08869483 500315.66329809</End>
        </Spiral>
        <Line length="100.00000000" staStart="1340.00000000">
          <Start>5300102.08869483 500315.66329809</Start> <End>5300094.45600298 500415.37158268</End>
        </Line>
      </CoordGeom>
      <Profile name="CL profile">
        <ProfAlign name="FG">
          <PVI>1000.0000 100.0000</PVI>
          <ParaCurve length="120.0000">1220.0000 106.6000</ParaCurve>
          <PVI>1440.0000 102.2000</PVI>
        </ProfAlign>
      </Profile>
      <Superelevation staStart="1160.0000" staEnd="1280.0000">
        <BeginRunoutSta>1080.0000</BeginRunoutSta> <BeginRunoffSta>1100.0000</BeginRunoffSta>
        <FullSuperSta>1160.0000</FullSuperSta> <FullSuperelev>6.0</FullSuperelev>
        <RunoffSta>1280.0000</RunoffSta> <StartofRunoutSta>1340.0000</StartofRunoutSta>
        <EndofRunoutSta>1360.0000</EndofRunoutSta> <AdverseSE>non-adverse</AdverseSE>
      </Superelevation>
    </Alignment>
  </Alignments>
  <Surfaces>
    <Surface name="EG">
      <Definition surfType="TIN">
        <Pnts>
          <P id="1">5299990.000 499990.000 98.500</P>
          <P id="2">5299990.000 500430.000 101.000</P>
          <P id="3">5300110.000 500430.000 103.500</P>
          <P id="4">5300110.000 499990.000 100.500</P>
        </Pnts>
        <Faces>
          <F n="0 0 2">1 2 3</F>
          <F n="1 0 0">1 3 4</F>
        </Faces>
      </Definition>
    </Surface>
  </Surfaces>
</LandXML>
```

Checked:
- **Geometry** (computed from the written text): joints identical, tangents continuous, every element reaches its `End` within 1e-8 m, stations add up to 1440. Elevation on the curve at 1220 is 105.85, high point at 1232.
- **Schema, core elements**: the document without the attributes and the `Curve/PI` that J-LandXML leaves out gives 0 messages against the unmodified subset schema printed in [J-LandXML 1.8][lx-jland], in .NET and Java.
- **Schema, full document**: 0 messages against that subset extended by hand with the optional attributes read from the mirror.
- **Not checked**: validation against the complete official XSD file, and import into Civil 3D or OpenRoads. Do both before release: `xmllint --noout --schema LandXML-1.2.xsd minimal.xml`.

### 3.14 IFC 4.3 alignment as a second format

- **Standard**: ISO 16739-1:2024, edition 2 ([ISO][lx-iso]). The documentation is CC BY-ND 4.0 ([IfcAlignment][lx-ifc-al]): link to it, do not adapt it.
- **Structure**: `IfcAlignment` with layouts `IfcAlignmentHorizontal`, `IfcAlignmentVertical`, `IfcAlignmentCant`, made of segments. Geometry: `IfcCompositeCurve` (horizontal), `IfcGradientCurve` (with profile), `IfcSegmentedReferenceCurve` (with cant) ([IfcAlignment][lx-ifc-al]).

| Entity | Attributes |
|---|---|
| [`IfcAlignmentHorizontalSegment`][lx-ifc-h] | `StartPoint`, `StartDirection`, `StartRadiusOfCurvature`, `EndRadiusOfCurvature`, `SegmentLength`, `GravityCenterLineHeight` (optional), `PredefinedType` |
| [`IfcAlignmentVerticalSegment`][lx-ifc-v] | `StartDistAlong`, `HorizontalLength`, `StartHeight`, `StartGradient`, `EndGradient`, `RadiusOfCurvature` (optional), `PredefinedType` |

- Horizontal types: LINE, CIRCULARARC, CLOTHOID, CUBIC, BLOSSCURVE, COSINECURVE, SINECURVE, HELMERTCURVE, VIENNESEBEND ([enum][lx-ifc-enum]). Vertical types: CONSTANTGRADIENT, CIRCULARARC, PARABOLICARC, CLOTHOID ([vertical][lx-ifc-v]).
- **Signs differ from LandXML**: points are x (east), y (north); direction counter-clockwise from +x; radius positive for left, negative for right; radius **0** means infinite ([horizontal][lx-ifc-h]). Gradients are ratios, uphill positive ([vertical][lx-ifc-v]).
- **Road superelevation** is not `IfcAlignmentCant`, which is for rail (from memory, unverified).
- **Writer**: IfcOpenShell has an `api.alignment` module with PI-method and vertical layouts, geometry creation and the closing zero-length segment ([source list][lx-ios]); LGPL-3.0 ([licence][lx-ios-lic]).
- **Civil 3D** needs the IFC 4.3 extension. The 2022 page said alignments were not imported ([2022][lx-c3d-ifc22]); the 2023 page says "Alignments import as individual arcs, spirals, and tangents." ([2023][lx-c3d-ifc23]), and warns that tangency may break through rounding. Current versions unverified.
- **OpenRoads**: IFC is in the Import Geometry format list ([help][lx-ord-imp]) and "IFCAlignment" is an export type ([help][lx-ord-exp]); fidelity unverified.
- **Verdict**: realistic as a second format, not the first. The horizontal and vertical parameters map one to one, but it adds a dual representation, a larger dependency and no superelevation. Ship LandXML first, keep the internal model neutral, then add IFC through IfcOpenShell as an optional extra.

## 4. Elevation and other data

All service answers quoted here were obtained on 2026-12-23. Labels used below:

- **[tested]**: the URL was called and gave the stated answer.
- **[derived]**: our own arithmetic on tested answers.
- **[unverified]**: from memory, or from a source that did not answer.

No data tile was downloaded, so nothing below was checked on the pixels of a GeoTIFF.

### 4.1 Recommendation in short
| Need | Use | Why |
|---|---|---|
| Terrain shipped in the repository | USGS 3DEP 1/3 arc-second, resampled once to a 10 m UTM grid | Public domain, full coverage, about 1.2 to 1.4 MB per window as 32-bit floats [derived] |
| Terrain for detail or validation | USGS 3DEP 1 m, resampled to 2 to 5 m | Same licence, but a raw window is about 120 to 135 MB [derived] |
| Streams | 3DHP flowlines and waterbodies | The maintained USGS product |
| Wetlands | USFWS National Wetlands Inventory | Only national polygon layer; needs its disclaimer |
| Real road, shipped | Census TIGER/Line | Clear reuse statement |
| Real road, reference (mileposts, speed, bridges) | WSDOT REST services | Best attributes, but no explicit open licence |
| OpenStreetMap | Avoid in the repository | ODbL share-alike |

### 4.2 USGS 3DEP elevation
#### Products

| Product | Horizontal reference | Vertical | Tiles | State |
|---|---|---|---|---|
| 1 m (project based) | NAD83 / UTM, metres ([1 m catalogue record](https://catalog.data.gov/dataset/1-meter-digital-elevation-models-dems-usgs-national-map-3dep-downloadable-data-collection)) | NAVD88, metres (same record) | 10 km x 10 km, 10,012 x 10,012 cells, so about 6 m of overlap per side ([tile metadata](https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/WA_EasternCascades_2019_B19/metadata/USGS_1M_10_x69y520_WA_EasternCascades_2019_B19.xml)) | Active |
| S1M (seamless 1 m) | NAD83(2011) / CONUS Albers, EPSG:6350 ([S1M record](https://catalog.data.gov/harvest_record/008de2f9-0afe-4dc6-b7ae-5ad5f2449e68/raw)) | NAVD88 with GEOID18, metres; nodata -999999 (same record) | 10 km x 10 km, COG | In production since mid-2025 ([USGS](https://www.usgs.gov/3d-elevation-program/about-3dep-products-services)); TNM returned 0 tiles for windows A, B and C [tested] |
| 1/3 arc-second (about 10 m) | Geographic NAD83, decimal degrees ([tile metadata](https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/n49w121/USGS_13_n49w121.xml)) | NAVD88, metres (same file) | 1 degree plus a small overlap | Active, seamless |
| 1 arc-second (about 30 m) | Cells in degrees; NAD83 as above [unverified] | NAVD88 ([service catalogue](https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer/query?where=1%3D1&geometry=-120.64315,48.52902&geometryType=esriGeometryPoint&inSR=4326&spatialRel=esriSpatialRelIntersects&outFields=*&returnGeometry=false&f=json)) | 1 degree | Active, seamless |
| 1/9 arc-second (about 3 m) | Geographic ([USGS](https://www.usgs.gov/3d-elevation-program/about-3dep-products-services)) | NAVD88 [unverified] | n/a | Not updated since January 2015, still distributed ([USGS](https://www.usgs.gov/3dep-product-news)) |

#### Exact URLs in the public bucket
| What | URL | State |
|---|---|---|
| 1/3 arc-second, newest | `https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/n49w121/USGS_13_n49w121.tif` | In [bucket listing](https://prd-tnm.s3.amazonaws.com/?list-type=2&prefix=StagedProducts/Elevation/13/TIFF/current/n49w121/), 460 MB, 2025-08-13 [tested] |
| 1/3 arc-second, dated | `.../Elevation/13/TIFF/historical/n49w121/USGS_13_n49w121_20250813.tif` | Same byte size as `current` [tested] |
| 1/3 arc-second, all tiles | `.../Elevation/13/TIFF/USGS_Seamless_DEM_13.vrt` | In [listing](https://prd-tnm.s3.amazonaws.com/?list-type=2&prefix=StagedProducts/Elevation/13/TIFF/&delimiter=/) [tested] |
| 1 arc-second | `.../Elevation/1/TIFF/current/n47w121/USGS_1_n47w121.tif` | In [listing](https://prd-tnm.s3.amazonaws.com/?list-type=2&prefix=StagedProducts/Elevation/1/TIFF/current/n47w121/) [tested] |
| 1 m | `.../Elevation/1m/Projects/<project>/TIFF/USGS_1M_<zone>_x<E>y<N>_<project>.tif` | From TNM API [tested] |

- Geographic tiles are named by their **north-west corner**: `n49w121` covers 48 to 49 N and 121 to 120 W ([TNM answer](https://tnmaccess.nationalmap.gov/api/v1/products?datasets=National%20Elevation%20Dataset%20(NED)%201/3%20arc-second&bbox=-120.70,48.49,-120.62,48.54&prodFormats=GeoTIFF&max=10)) [tested].
- 1 m names give the UTM zone, then the **west edge** and **north edge** in units of 10 km. Example: `x54y513` is E 540,000 to 550,000 and N 5,120,000 to 5,130,000 [derived].
- Older 1 m files use another pattern: `USGS_one_meter_x54y513_WA_Western_South_2016.tif` [tested].

#### Cloud-optimised?
- USGS says its DEMs moved to Cloud Optimized GeoTIFF in 2020 ([FAQ](https://www.usgs.gov/faqs/what-types-elevation-datasets-are-available-what-formats-do-they-come-and-where-can-i-download)).
- Its 2019 notice says software can stream only the part it needs ([USGS notice](https://www.usgs.gov/news/technical-announcement/usgs-digital-elevation-models-dem-switching-new-distribution-format)).
- S3 supports the HTTP `Range` header ([AWS GetObject](https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetObject.html)), and the COG layout is made to keep the number of requests low ([GDAL](https://gdal.org/en/stable/drivers/raster/cog.html)).
- So a windowed read with GDAL `/vsicurl/` or rasterio should work. This was **not tested** here, nor was the bucket's CORS policy for direct browser reads, nor whether the older `USGS_one_meter_*` files are COG [unverified].

#### The National Map access API
- Base: `https://tnmaccess.nationalmap.gov/api/v1/products`. No key was needed [tested].
- Parameters used: `datasets`, `bbox=minLon,minLat,maxLon,maxLat`, `prodFormats=GeoTIFF`, `max`.
- Dataset names ([list](https://tnmaccess.nationalmap.gov/api/v1/datasets?)): `National Elevation Dataset (NED) 1/3 arc-second`, the same with `1 arc-second` or `1/9 arc-second`, `Digital Elevation Model (DEM) 1 meter`, `Seamless 1-m DEM (S1M)` [tested].
- Working example, 4 tiles for window A: [1 m query](https://tnmaccess.nationalmap.gov/api/v1/products?datasets=Digital%20Elevation%20Model%20(DEM)%201%20meter&bbox=-120.68,48.503,-120.615,48.56&prodFormats=GeoTIFF&max=20) [tested].
- **Trap:** the 1/3 arc-second answer lists only `historical` files. Build the `current` URL yourself.
- **Trap:** a returned tile only means that its bounding box overlaps the window. 1 m tiles overlap window D, yet all road samples there came from the 10 m product [tested].

#### Dynamic image service
- Service: [3DEPElevation/ImageServer](https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer). Pixel type F32, native reference EPSG:3857, at most 8000 x 8000 pixels per request [tested].
- Working `exportImage` request for window C, in NAD83 / UTM 10N [tested, JSON only]:

```
https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer/exportImage
  ?bbox=-122.442,46.296,-122.364,46.340&bboxSR=4269&imageSR=26910&size=600,490
  &format=tiff&pixelType=F32&noData=-9999&interpolation=RSP_BilinearInterpolation&f=json
```

- `f=json` returns a temporary `href` and the true extent; `f=image` streams the file. Other `interpolation` values are `RSP_NearestNeighbor`, `RSP_CubicConvolution` and `RSP_Majority` ([Esri reference](https://developers.arcgis.com/rest/services-reference/enterprise/export-image/)).
- The server adjusts the bbox so that pixels are square (`adjustAspectRatio`, same page). Always read `extent` back; do not assume the requested one.
- By default the service uses the best source at each place. To force the 10 m product, add `mosaicRule={"mosaicMethod":"esriMosaicLockRaster","lockRasterIds":[5427]}`. This was tested with `getSamples` for tile n49w121.
- Raster ids today: n49w121 = 5427, n47w121 = 4479, n47w123 = 4396, n47w118 = 5433 ([catalogue query](https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer/query?where=Name%3D%27n47w121%27+OR+Name%3D%27n47w123%27+OR+Name%3D%27n49w121%27&outFields=OBJECTID,Name,title,LowPS,pubdate&returnGeometry=false&f=json)) [tested]. They may change, so look them up.
- The service can lag the bucket: it held the 2024-06-17 version of n49w121, while the bucket had 2025-08-13 [tested].
- `getSamples` takes many points in one request and returns the source resolution of each. It is the quickest way to get a road profile and to see whether 1 m data is really there [tested with 21 points].

For a reproducible repository, use a dated `historical` file and record its name. The service is a moving mosaic.

#### Elevation Point Query Service
- `https://epqs.nationalmap.gov/v1/json?x=-120.66466&y=48.52403&wkid=4326&units=Meters&includeDate=true` returned 1661.95 m, resolution 1, date 7/6/2020, without a key [tested].
- One point per request. Values are interpolated from the dynamic service ([USGS FAQ](https://usgs.gov/faqs/how-accurate-are-elevations-generated-elevation-point-query-service-national-map)).

#### Accuracy
| Product | Figure | Source |
|---|---|---|
| 1/3 arc-second, CONUS | RMSE 0.82 m (2022), against almost 25,000 NGS OPUS points | [USGS FAQ](https://www.usgs.gov/faqs/what-vertical-accuracy-seamless-3dep-dems) |
| Same, by check-point set | 0.35 m (50,486 lidar check points), 0.82 m (24,707 OPUS), 1.71 m (658,445 benchmarks) | [Stoker and Miller 2022](https://www.mdpi.com/2072-4292/14/4/940) |
| Same, older | RMSE 1.55 m (2013) | [USGS FAQ](https://www.usgs.gov/faqs/what-vertical-accuracy-seamless-3dep-dems) |
| Dynamic service (mixed sources) | RMSE 0.53 m | Same FAQ |
| Lidar quality level 2 | RMSEz at most 0.100 m on non-vegetated ground, pulse spacing at most 0.71 m, 1 m DEM cell | [Lidar Base Specification tables](https://www.usgs.gov/ngp-standards-and-specifications/lidar-base-specification-tables) |

- The 1.55 m figure is normally credited to Gesch et al. 2014 (USGS OFR 2014-1008). That report answered 403, so the attribution is [unverified].
- The 10 cm figure holds for flat, open surfaces only ([Stoker and Miller 2022](https://www.mdpi.com/2072-4292/14/4/940)). Expect worse on steep forested slopes, exactly where this program works.

#### Licence and credit
- Data from The National Map is free and in the public domain ([USGS terms](https://www.usgs.gov/faqs/what-are-terms-uselicensing-map-services-and-data-national-map)).
- Requested credit for data: "Data available from U.S. Geological Survey, National Geospatial Program." (same page).
- The tile metadata asks anyone who modifies the data to describe the changes and not to imply USGS endorsement ([metadata](https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/n49w121/USGS_13_n49w121.xml)). Clipping and reprojecting are changes: say so in a `DATA.md`.
- No account is needed ([USGS FAQ](https://www.usgs.gov/faqs/what-types-elevation-datasets-are-available-what-formats-do-they-come-and-where-can-i-download)).

### 4.3 Water, wetlands, land cover, hazards
#### Streams

- NHD was retired on 1 October 2023 and is no longer maintained ([USGS NHD](https://www.usgs.gov/national-hydrography/national-hydrography-dataset)). NHDPlus HR and WBD are also legacy, for reference only ([USGS 3DHP access](https://www.usgs.gov/3d-hydrography-program/access-3dhp-data-products)).
- **3DHP is the maintained product.** It holds lidar-derived hydrography where that exists and NHD elsewhere ([service description](https://3dhp.nationalmap.gov/arcgis/rest/services/usgs_3dhp_all/MapServer?f=json)). Density therefore changes from place to place.
- Service: `https://3dhp.nationalmap.gov/arcgis/rest/services/usgs_3dhp_all/MapServer`. Layer 50 = Flowline, layer 60 = Waterbody; JSON, GeoJSON and PBF; 2,500 records per request [tested].
- The older `hydro.nationalmap.gov` 3DHP and NHD addresses timed out (504) on three of five calls. Do not build on them.
- Licence: public domain under [The National Map terms](https://www.usgs.gov/faqs/what-are-terms-uselicensing-map-services-and-data-national-map).
- Flowlines are centre lines without width. A buffer rule must come from the program, not from the data.

#### Wetlands
- Service: `https://fwspublicservices.wim.usgs.gov/wetlandsmapservice/rest/services/Wetlands/MapServer/0`. Polygons; 500 records per request; GeoJSON supported [tested]. WMS address in the [catalogue record](https://catalog.data.gov/dataset/usfws-national-wetlands-inventory).
- Disclaimer to repeat: wetlands follow a biological definition, and the data does not define the limits of any government's jurisdiction ([FWS FAQ](https://fws.gov/node/265706)). Some habitats and farmed wetlands are left out ([FWS limitations](https://www.fws.gov/page/wetlands-data-limitations-exclusions-and-precautions)).
- Licence: **no explicit licence was found** on the catalogue or FAQ pages. As a US federal work it should be public domain [unverified]. Cite the dataset DOI, [10.7944/USFWS.NWI](https://doi.org/10.7944/USFWS.NWI), as FWS asks.
- NWI also holds rivers and lakes as polygons [unverified]. Filter on the wetland type before counting "wetland avoided".

#### Land cover
- Annual NLCD: 30 m cells. Legacy NLCD (2001 to 2021) is no longer produced and must not be compared with it ([MRLC FAQ](https://mrlc.gov/faq)).
- WCS 1.0.0 answers; WCS 2.0.1 GetCapabilities gave a 500 error. Formats GeoTIFF, TIFF, PNG; EPSG:5070 only; years 1985 to 2025 ([DescribeCoverage](https://www.mrlc.gov/geoserver/mrlc_Land-Cover-Native_conus_year_data/wcs?service=WCS&version=1.0.0&request=DescribeCoverage&coverage=mrlc_Land-Cover-Native_conus_year_data:Land-Cover-Native_conus_year_data)) [tested].
- GetCoverage pattern, built from that answer and **not tested**:

```
https://www.mrlc.gov/geoserver/mrlc_Land-Cover-Native_conus_year_data/wcs?service=WCS&version=1.0.0
  &request=GetCoverage&coverage=mrlc_Land-Cover-Native_conus_year_data:Land-Cover-Native_conus_year_data
  &crs=EPSG:5070&bbox=<xmin,ymin,xmax,ymax>&resx=30&resy=30&time=2024-01-01T00:00:00.000Z&format=GeoTIFF
```

- Licence: the service states no fees and no access constraints ([WCS capabilities](https://www.mrlc.gov/geoserver/mrlc_Land-Cover-Native_conus_year_data/wcs?service=WCS&version=1.0.0&request=GetCapabilities)). USGS data release, so public domain is expected [unverified]. Citation DOI: [10.5066/P94UXNTS](https://doi.org/10.5066/P94UXNTS).
- The USGS S3 copy is requester-pays ([USGS](https://www.usgs.gov/centers/eros/science/annual-nlcd-data-access)), so it needs an AWS account. Skip it.

#### Hazards (optional)
| Layer | Service | State |
|---|---|---|
| Avalanche paths near state routes | `https://data.wsdot.wa.gov/arcgis/rest/services/Shared/AvalanchePaths/FeatureServer/0` | 16 paths in window A [tested]; good avoid polygons |
| FEMA flood zones | `https://hazards.fema.gov/arcgis/rest/services/public/NFHL/MapServer` | Connection reset, not retried; layer ids [unverified] |
| WA DNR landslides | `https://gis.dnr.wa.gov/site1/rest/services/Public_Geology/Landslides/MapServer` | Answered "Token Required"; not pursued. Slope can be computed from the DEM instead |

### 4.4 OpenStreetMap: avoid it in the repository
- A derivative database that is made public must stay under ODbL ([OSMF FAQ](https://osmfoundation.org/wiki/Licence_and_Legal_FAQ)). A clipped or simplified road file in a public repository is most likely such a database (our reading, not legal advice).
- A produced work, such as a picture, can carry another licence. Attribution is still required, and recipients may ask for the database behind it (same FAQ).
- Independent data beside it is a collective database and keeps its own licence (same FAQ). So OSM would not infect the code or the DEM, but it would add a second licence, a notice, and doubt about every file derived from it.
- **Recommendation:** ship no OSM data. TIGER and WSDOT give the same road. If OSM tiles are ever shown as a live background, they need the attribution line and are not stored.

### 4.5 Real-road geometry
| Source | Content | Licence | Judgement |
|---|---|---|---|
| Census TIGER/Line | All roads by county, NAD83 | Not copyrighted; CC0 in the licence field; Census Bureau must be acknowledged; "TIGER/Line" is a trademark ([2025 record](https://catalog.data.gov/dataset/tiger-line-shapefile-2025-county-del-norte-county-ca-all-roads)) | **Ship this** |
| WSDOT LRS and points | State routes 1:24K with mileposts, updated yearly | Only a liability disclaimer, no grant of rights ([item info](https://data.wsdot.wa.gov/arcgis/rest/services/Shared/LRSData/MapServer/9/iteminfo?f=json)) | **Best content; use as reference** |
| USGS National Transportation Dataset | Mostly TIGER with limited corrections ([record](https://catalog.data.gov/dataset/usgs-national-transportation-dataset-ntd-downloadable-data-collection)) | Public domain (same record) | No gain; the state file is 238 MB |
| USFS roads | Forest Service roads only, open ones in this layer ([record](https://catalog.data.gov/dataset/national-forest-system-roads-feature-layer)) | Disclaimer; no licence named there | Not for state routes |

#### TIGER/Line
- County pattern: `https://www2.census.gov/geo/tiger/TIGER2026/ROADS/tl_2026_<SSCCC>_roads.zip` ([2026 listing](https://www2.census.gov/geo/tiger/TIGER2026/ROADS/)) [tested].
- Files needed: Okanogan 53047 (5.1 MB, window A), Chelan 53007 (3.5 MB, west edge of A), Kittitas 53037 (2.1 MB, B), Cowlitz 53015 (2.3 MB, C), Asotin 53003 (526 KB, spare D).
- Live query without a download: [TIGERweb Transportation](https://tigerweb.geo.census.gov/arcgis/rest/services/TIGERweb/Transportation/MapServer?f=json), layer 6 for secondary roads such as state routes [tested].
- Census warns that the coordinates may not suit engineering work ([record](https://catalog.data.gov/dataset/tiger-line-shapefile-2025-county-del-norte-county-ca-all-roads)); no figure is given there.
- Our check at the Washington Pass hairpin: 41 TIGERweb vertices lie on average 2.8 m, at most 8.8 m, from the WSDOT line [derived]. That is good enough for a map comparison, not for curve radii below about 50 m.
- **Trap:** the same line appears several times under different names ("Hwy 20", "N Cascades Hwy", "State Rte 20") [tested]. Remove duplicates before measuring length.

#### WSDOT services (root `https://data.wsdot.wa.gov/arcgis/rest/services/Shared/`)
| Service | Use |
|---|---|
| `LRSData/FeatureServer/9` | Route lines with measures; field `RouteIdentifier` is e.g. `020i` (increasing) |
| `AllStateRoutePoints/FeatureServer/0` | A point every 0.01 mile with milepost, latitude, longitude, azimuth |
| `MilepostValues/FeatureServer/3` | A point every 0.1 mile |
| `RoadwayCharacteristicData/FeatureServer/4` | Legal speed limits; layers 3, 7 and 9 give lanes, roadway width, shoulder |
| `BridgeData/FeatureServer/2` | Bridges with milepost, length, year |

- **No open layer for horizontal curves or vertical grades** was found in the [Shared folder list](https://data.wsdot.wa.gov/arcgis/rest/services/Shared?f=json) or in the 14 [roadway characteristic layers](https://data.wsdot.wa.gov/arcgis/rest/services/Shared/RoadwayCharacteristicData/FeatureServer?f=json).
- WSDOT does have a Horizontal and Vertical Alignment Report from construction contracts (radius, superelevation, grades, vertical curve lengths). It is supplied on request to the roadway office ([WSDOT](https://wsdot.wa.gov/about/transportation-data/roadway-data/roadway-reports-request)). This is the ideal ground truth; asking is a step for the project owner.
- Ask the WSDOT GIS data steward for a reuse statement before shipping WSDOT geometry. Until then, cite values (mileposts, speeds) and ship TIGER lines.

### 4.6 Three places in Washington (plus one spare)
Method: end points are WSDOT milepost coordinates. Road length is the milepost difference (4.0 miles = 6.44 km in each case). Elevations come from the Elevation Point Query Service. Grades, radii and distances are [derived].

| | A. Mountain pass | B. River canyon | C. Foothills |
|---|---|---|---|
| Road | SR 20, North Cascades Highway, east side of Washington Pass | SR 821, Yakima River Canyon Road | SR 504, Spirit Lake Memorial Highway |
| Mileposts | 162.0 to 166.0 | 12.0 to 16.0 | 30.0 to 34.0 |
| County, FIPS | Okanogan, 53047 (window also touches Chelan, 53007) | Kittitas, 53037 | Cowlitz, 53015 |
| Start (lat, lon) | 48.52403, -120.66466 | 46.81168, -120.44443 | 46.32546, -122.42752 |
| End (lat, lon) | 48.54900, -120.63097 | 46.85485, -120.47385 | 46.31053, -122.37771 |
| Elevation start / end | 1662.0 m / 1330.3 m | 407.1 m / 410.0 m | 521.2 m / 882.8 m |
| Straight distance | 3.73 km | 5.30 km | 4.18 km |
| Road / straight | 1.73 | 1.21 | 1.54 |
| Mean grade, road | -5.2 % | 0.0 % net, but 67 m up and 64 m down | +5.6 % |
| Mean grade, straight line | -8.9 % | 0.1 % | +8.7 % |
| Steepest sampled section | about 7 % | about 5.5 % | about 7 % |
| Tightest curve found | radius about 110 m (hairpin, MP 163.26 to 163.51) | about 140 m (MP 13.9) | about 210 m (MP 32.1) |
| Legal speed limit | 60 mph | 45 mph | 55 mph |
| State bridges on the section | none | Lmuma Creek, 66 ft, 1924, MP 12.71 | none (Hoffstadt Creek, 2,340 ft, is just before, MP 29.48) |
| DEM window (W, S, E, N) | -120.680, 48.503, -120.615, 48.560 | -120.490, 46.800, -120.430, 46.866 | -122.442, 46.296, -122.364, 46.340 |
| Window size | 4.8 x 6.3 km | 4.6 x 7.3 km | 6.0 x 4.9 km |
| 1/3 arc-second tile | n49w121 | n47w121 | n47w123 |
| 1 m lidar | yes, all samples on the road | yes, all samples | yes, all samples |
| 1 m tiles | x67y538, x67y539 | x69y519, x69y520 | x54y513, x54y514 |
| 1 m projects | WA_NorthCentral_2021_B21, WA_EasternCascades_2019_B19 | WA_EasternCascades_2019_B19 | WA_Western_South_2016, WA_FEMAHQ_2018_D18, WA_CentralWildfire_D22 (overlapping) |
| 3DHP flowlines / NWI polygons in window | 58 / 25 | 73 / 53 | 643 (slightly smaller box) / 258 |

Evidence, all [tested]:

- Coordinates: [SR 20](https://data.wsdot.wa.gov/arcgis/rest/services/Shared/MilepostValues/FeatureServer/3/query?where=StateRouteNumber%3D%27020%27+AND+Direction%3D%27i%27+AND+SRMP%3E%3D162+AND+SRMP%3C%3D167&outFields=ARM,SRMP,Longitude,Latitude&orderByFields=ARM&returnGeometry=false&f=json), [SR 821](https://data.wsdot.wa.gov/arcgis/rest/services/Shared/MilepostValues/FeatureServer/3/query?where=StateRouteNumber%3D%27821%27+AND+Direction%3D%27i%27+AND+SRMP%3E%3D12+AND+SRMP%3C%3D16&outFields=ARM,SRMP,Longitude,Latitude&orderByFields=ARM&returnGeometry=false&f=json), [SR 504](https://data.wsdot.wa.gov/arcgis/rest/services/Shared/MilepostValues/FeatureServer/3/query?where=StateRouteNumber%3D%27504%27+AND+Direction%3D%27i%27+AND+SRMP%3E%3D29.9+AND+SRMP%3C%3D35.1&outFields=ARM,SRMP,RelRouteType,Longitude,Latitude&orderByFields=ARM&returnGeometry=false&f=json).
- Speeds: [SR 821 query](https://data.wsdot.wa.gov/arcgis/rest/services/Shared/RoadwayCharacteristicData/FeatureServer/4/query?where=RouteIdentifier+LIKE+%27821%25%27&outFields=RouteIdentifier,SpeedLimit,BeginStateRouteMilepost,EndStateRouteMilepost,SnapshotDate&returnGeometry=false&f=json); the other routes use the same pattern.
- 1 m tiles: [window A](https://tnmaccess.nationalmap.gov/api/v1/products?datasets=Digital%20Elevation%20Model%20(DEM)%201%20meter&bbox=-120.68,48.503,-120.615,48.56&prodFormats=GeoTIFF&max=20), [window B](https://tnmaccess.nationalmap.gov/api/v1/products?datasets=Digital%20Elevation%20Model%20(DEM)%201%20meter&bbox=-120.49,46.80,-120.43,46.865&prodFormats=GeoTIFF&max=20), [window C](https://tnmaccess.nationalmap.gov/api/v1/products?datasets=Digital%20Elevation%20Model%20(DEM)%201%20meter&bbox=-122.44,46.29,-122.34,46.34&prodFormats=GeoTIFF&max=20).

#### Why each is interesting, and what makes the comparison unfair
**A. SR 20.** The straight line is steeper than a normal maximum grade, so the road must gain length; the real answer is one large hairpin.
- Unfair: 16 mapped avalanche paths constrain the real line, and the road closes each winter for avalanche risk ([WSDOT notice](https://content.govdelivery.com/accounts/WADOT/bulletins/43490c1)).
- Unfair: the highway was finished in 1972 ([HistoryLink](https://www.historylink.org/file/11043)), so it follows older standards.
- The 60 mph limit is legal, not a design speed: a 110 m radius is far below what 60 mph needs. Do not feed 60 mph to the optimiser.
- Land status (national forest, outside the national park) is [unverified].

**B. SR 821.** Net grade is zero, yet the road climbs about 50 m and comes down again between MP 13.4 and 14.6 [tested], apparently cutting over a spur instead of following the river (our reading of the profile). That is a clean test of earthwork against length and water.
- Unfair: a BNSF railway shares the canyon and lies west of the highway ([Wikipedia](https://en.wikipedia.org/wiki/Washington_State_Route_821)). None of the avoid layers above contains it.
- Unfair: built 1920 to 1924 and partly realigned in 1963; lanes about 11 ft with few shoulders (same source). It is an old standard.
- The river must be an avoid polygon, not a flowline; use 3DHP waterbodies or NWI.

**C. SR 504.** The most modern road here: reconstruction began in 1988 ([WSDOT](https://wsdot.wa.gov/construction-planning/search-projects/sr-504-south-coldwater-slide-spirit-lake-outlet-bridge-washout)) and the first section opened in October 1992 ([Wikipedia](https://en.wikipedia.org/wiki/Washington_State_Route_504)). It is the fairest comparison, with many streams and wetlands to avoid.
- Unfair: the line was deliberately placed high above the valley damaged by the 1980 eruption (same source), and end points at MP 30 and 34 already accept that choice.
- Design speed and grade limits were not found [unverified].
- The road is closed beyond MP 45.2 because of a 2023 slide (same WSDOT page), well outside the window.

**D. Spare: SR 129, Rattlesnake Grade** (Asotin County, 53003, MP 5.0 to 9.0), the hardest hairpin test.

- Start 46.04691, -117.24280 at 435.9 m; end 46.06379, -117.23235 at 760.1 m (point service).
- Road 6.44 km against 2.04 km straight (ratio 3.2); mean grade 5.0 % on the road, 15.9 % on the straight line.
- Nine turns on the climb ([Wikipedia](https://en.wikipedia.org/wiki/Washington_State_Route_129)). Legal speed 50 mph to MP 5.67, then 40 mph [tested].
- Window -117.255, 46.036, -117.218, 46.073 (2.9 x 4.1 km, UTM zone **11**), tile n47w118. Road samples came from the 10 m product, not from 1 m lidar [tested].

It has no visible road bench in the 10 m data (see 4.7), which makes it the least biased site. Consider it if the optimiser can produce switchbacks.

Others sampled: SR 971 Navarre Coulee (223 m to 492 m, mostly gentle) and SR 7 north of Morton (306 m to 532 m, rolling; samples came from the 1/9 arc-second product) [tested].

### 4.7 Traps
1. **The existing road is already in the DEM, also at 10 m.** We sampled a cross-section of SR 20 at MP 164.5, 40 m to each side [tested]:

| Offset from centre (m) | -40 | -24 | -16 | -8 | 0 | +8 | +16 | +24 | +40 |
|---|---|---|---|---|---|---|---|---|---|
| 1 m product (m) | 1496.7 | 1483.4 | 1471.7 | 1471.5 | 1471.8 | 1471.0 | 1465.9 | 1460.1 | 1450.8 |
| 1/3 arc-second (m) | 1495.7 | 1482.9 | 1474.8 | 1471.6 | 1471.7 | 1470.2 | 1465.4 | 1459.4 | 1449.3 |

   - Both show a flat bench, about 25 m wide at 1 m and about 16 m at 10 m, on a slope of 70 to 90 %. An optimiser will find the old road and get its earthwork almost free.
   - Two similar sections on SR 129 (MP 7.3 and 8.6) showed no bench in the 10 m data [tested].
   - Remedies: cut out a strip of about 40 m each side of the known road and interpolate across it; report results with and without this repair; and never present earthwork savings against the real road without the caveat.
   - Dated 2012 tiles exist, e.g. `USGS_13_n49w121_20120601.tif`. They predate the lidar projects listed above and may lack the bench [unverified].
2. **NAD83 is not WGS84.** The same WSDOT point differs by 1.27 m between its `Longitude`/`Latitude` attributes and its geometry requested as EPSG:4326 (the geometry is 1.10 m west and 0.65 m north) [derived]. We infer that the attributes are NAD83, although the layer text says WGS84. This is harmless at 10 m, visible at 1 m. Work in NAD83 / UTM (EPSG:26910; 26911 for site D) and convert only for the web map.
3. **Heights are NAVD88, not ellipsoid heights.** GPS or some 3D-globe heights differ by about 20 m in this region [unverified].
4. **Feet and metres.** 3DEP rasters are in metres. WSDOT mileposts are miles, bridge lengths are feet, and avalanche road elevations are evidently feet (e.g. 5,200) [tested].
5. **Milepost is not always distance.** `SRMP` is the signed milepost, `ARM` the accumulated distance; on SR 20 they differ by 0.5. Use `ARM` for lengths.
6. **Nodata.** S1M uses -999999 ([record](https://catalog.data.gov/harvest_record/008de2f9-0afe-4dc6-b7ae-5ad5f2449e68/raw)). The checked metadata of the 1 m and 1/3 arc-second tiles does not state a value: read it from the file. Request a buffer and mask nodata before interpolating, or false cliffs appear.
7. **10 m cells are not square.** One 1/3 arc-second cell is 10.29 m north-south but only 6.84 m east-west at 48.5 N and 7.07 m at 46.8 N [derived]. Computing slope on the raw grid gives wrong grades. Warp once to UTM (bilinear or cubic), never twice, and never use nearest neighbour for slope. Do not compute in Web Mercator either (the image service's native reference): lengths there are stretched by about 1.5 at 48.5 N [derived].
8. **Bridges are removed** from bare-earth DEMs, while the road over a culvert stays and cuts the stream channel ([USGS surface rules](https://www.usgs.gov/ngp-standards-and-specifications/lidar-base-specification-digital-elevation-model-surface)). A profile along the real road dips under each bridge; this is why window C starts after the Hoffstadt Creek bridge.
9. **Hydro-flattening.** Rivers at least 30 m wide and lakes of at least 0.8 ha are flattened (same page). The DEM shows the water surface, not the bed, so the Yakima River looks like perfect flat road land. Water must be an explicit avoid polygon.
10. **Seams.** 1 m data is seamless inside a project but not always across projects ([record](https://catalog.data.gov/dataset/1-meter-digital-elevation-models-dems-usgs-national-map-3dep-downloadable-data-collection)). Window A crosses such a limit: its two ends came from different acquisitions (2020 and 2022) [tested].
11. **Forest.** Ground under dense trees is interpolated from few returns, so 1 m cells there are less certain than the 10 cm figure suggests [unverified].

### 4.8 Not verified
- Windowed reads by HTTP range request, CORS headers, and nodata values inside the GeoTIFF files.
- Gesch et al. 2014 (403) and the lineage of the 2012 tiles (403).
- FEMA layer ids, WA DNR landslide data, MRLC GetCoverage output.
- Explicit licence texts for NWI, Annual NLCD and WSDOT GIS data.
- Design speeds of the four roads. Curve radii are estimates from 1:24K linework.

## 5. Prior art

Evidence marks: **[F]** full text read (at least the sections used), **[A]** abstract or landing page only, **[S]** only a search-result extract seen, **[B]** only the bibliographic record checked (Crossref), **[D]** own derivation or own computation, **[M]** from memory, not checked. Every title, author list, journal, year and DOI below was checked against Crossref or the publisher record unless marked otherwise. The UBC thesis repository (cIRcle) refuses automated reading, so UBC theses were not used; the arXiv versions of the papers were.

### 5.1 Short answer

- No paper found proves global optimality for the full 3D problem (plan, profile and earthwork together). The authors who combine them say themselves that the outer (plan) problem is only solved locally: [Mondal et al. 2015](https://arxiv.org/pdf/1507.02714) [F], [Vázquez-Méndez et al. 2018](https://minerva.usc.gal/bitstreams/74620293-946a-4bcf-9494-6b426f8b34d3/download) [F].
- For a **fixed plan line** the vertical alignment with earthwork and haul is an LP, a MILP or a convex QCQP, depending on the details (section 5.3). This part can be solved to a proven gap.
- The closest prior art to "lattice over position, heading and elevation" is the constrained 3D hybrid A* of [Zhang et al. 2024](https://doi.org/10.1016/j.autcon.2024.105645) [S], with [code but no licence](https://github.com/zhangtianlong-git/3D-CHA-for-3D-road-design) [F: README and terrain script].
- No public benchmark set exists as far as I could find. One analytic test terrain with unit costs and a published best value can be rebuilt completely (section 5.5, case T1).

### 5.2 Literature by method

**Evolutionary methods, Maryland group (HAO model)**

| Work | Minimises / method | Variables and constraints | Test and result | Mark |
|---|---|---|---|---|
| Jong, Schonfeld 1999, "Cost Functions for Optimizing Highway Alignments", TRR 1659:58-67, [doi](https://doi.org/10.3141/1659-08) | Cost model used by the later GA papers | – | not read | [B] |
| Jong, Jha, Schonfeld 2000, "Preliminary Highway Design with Genetic Algorithms and GIS", CACAIE 15(4):261-271, [doi](https://doi.org/10.1111/0885-9507.00190) | GA coupled with GIS | plan line from intersection points (PIs) | not read | [B] |
| Jong, Schonfeld 2003, "An evolutionary model for simultaneously optimizing three-dimensional highway alignments", TR-B 37(2):107-128, [doi](https://doi.org/10.1016/S0191-2615(01)00047-9) | Total cost; evolutionary algorithm with problem-specific operators | PI coordinates in 3D; minimum radius, grade, vertical curves | artificial terrain; numbers behind paywall, **not obtained** | [S] |
| Jha, Schonfeld 2004, "A highway alignment optimization model using GIS", TR-A 38(6):455-481, [doi](https://doi.org/10.1016/j.tra.2004.04.001) | as above with GIS land costs | as above | not read | [B] |
| Kim, Jha, Son 2005, stepwise GA, TR-B 39(4):339-360, [doi](https://doi.org/10.1016/s0191-2615(04)00084-0) | GA in divided study areas | as above | better and faster than the one-step GA in the example ([abstract](https://ideas.repec.org/a/eee/transb/v39y2005i4p339-360.html)) | [A] |
| Kang 2008, PhD thesis, Univ. of Maryland, [PDF](https://api.drum.lib.umd.edu/server/api/core/bitstreams/8c7e9ad7-a674-4eed-89f7-e4bf9255d14d/content); Kang, Jha, Schonfeld 2012, TR-C 21(1):257-286, [doi](https://doi.org/10.1016/j.trc.2011.09.006) | Length, land, earthwork, structures, optional user costs; GA with feasibility screening | PIs, grades, fixed design speed | Brookeville bypass, case T3 | thesis [F], paper [B] |

The Maryland results depend on the number of PIs without a clear trend (4 PIs 4.85 M$, 5 PIs 4.33 M$, 6 PIs 5.66 M$, 7 PIs 4.92 M$; [thesis](https://api.drum.lib.umd.edu/server/api/core/bitstreams/8c7e9ad7-a674-4eed-89f7-e4bf9255d14d/content) [F]). More PIs can copy any solution with fewer PIs almost exactly, so the 6 and 7 PI runs were not at their global optimum [D].

**Vertical alignment and earthwork (fixed plan line)**

| Work | Contribution | Mark |
|---|---|---|
| Easa 1988, "Selection of roadway grades that minimize earthwork cost using linear programming", TR-A 22(2):121-136, [doi](https://doi.org/10.1016/0191-2607(88)90024-6) | Enumerates feasible grades, then a haul LP for each; no guarantee for the whole (described in [arXiv 1701.01768](https://arxiv.org/pdf/1701.01768)) | [B], method second-hand |
| Goh, Chew, Fwa 1988, TR-B 22(6):399-409, [doi](https://doi.org/10.1016/0191-2615(88)90021-5) | Dynamic programming and state parametrisation for the profile ([abstract](https://ideas.repec.org/a/eee/transb/v22y1988i6p399-409.html)) | [A] |
| Moreb 1996, EJOR 93(1):148-154, [doi](https://doi.org/10.1016/0377-2217(95)00095-X) | Grades and earthwork in one LP; piecewise-linear profile, so it has kinks | second-hand |
| Moreb, Aljohani 2004, J. Syst. Sci. Syst. Eng. 13(2):245-252, [doi](https://doi.org/10.1007/s11518-006-0163-1); Moreb 2009, JIMO 5(2):275-283, [doi](https://doi.org/10.3934/jimo.2009.5.275) | Quadratic, then general spline profile; claims an LP for any spline | [A] |
| Koch, Lucet 2010, "A note on: Spline technique…", JIMO 6(2):393-400, [doi](https://doi.org/10.3934/jimo.2010.6.393) | **Corrects Moreb 2009**: gap and slope constraints fixed; the slope constraints stay linear only up to quadratic splines | [A] |
| Hare, Koch, Lucet 2011, EJOR 215(2):470-480, [doi](https://doi.org/10.1016/j.ejor.2011.06.011) | MILP with blocks (rivers, rock that must be opened first); gives earthwork as about 25 % of road construction cost ([abstract](https://ideas.repec.org/a/eee/ejores/v215y2011i2p470-480.html)) | [A] |
| Hare, Hossain, Lucet, Rahman 2014, C&OR 44:161-173, [doi](https://doi.org/10.1016/j.cor.2013.11.005) | Quasi-network flow (QNF): haul variables linear, not quadratic, in the number of sections | second-hand |
| Hare, Lucet, Rahman 2015, EJOR 241(3):631-641, [doi](https://doi.org/10.1016/j.ejor.2014.08.035) | Side slopes by horizontal slabs; ignoring side slopes gave cost errors above 20 % ([abstract](https://ideas.repec.org/a/eee/ejores/v241y2015i3p631-641.html)) | [A] |
| Beiranvand, Hare, Lucet, Hossain 2017, Eng. Opt. 49(10):1777-1795, [doi](https://doi.org/10.1080/0305215X.2016.1271880), [arXiv](https://arxiv.org/pdf/1701.01768) | Multi-haul QNF: 60 problems from 7 roads (1–20 km, 50–450 sections). Mean cost error 0.47 % (max. 2.20 %) against the complete transport model, about 8 times faster; the single-haul QNF is wrong by 26–57 % on average | [F] |
| Momo, Hare, Lucet 2023, CACAIE 38(2):211-224, [doi](https://doi.org/10.1111/mice.12879) | Side slopes as convex quadratic constraints; large roads in minutes where the MILP found nothing in hours | [S] |
| Ayman, Hare, Lucet 2023, Eng. Opt. 56(7):1140-1163, [doi](https://doi.org/10.1080/0305215x.2023.2227841) | QNF for road networks | [B] |
| Sadhukhan, Hare, Lucet 2025, Eng. Opt. 58(8):2199-2226, [doi](https://doi.org/10.1080/0305215x.2025.2553635), [arXiv](https://arxiv.org/pdf/2508.15953) | Unified MILP and a convex QCQP. 32 roads, 1,508 stations, 66 km: MILP out of memory or over 30 min, convex model 8.9 s. With 3 materials the MILP answer was 7.21 % cheaper, because the convex model fits the volumes | [F] |
| Fwa, Chan, Sim 2002, J. Transp. Eng. 128(5):395-402, [doi](https://doi.org/10.1061/(asce)0733-947x(2002)128:5(395)) | GA for the profile | [B] |
| Burdett, Kozan 2014, EJOR 238(3):741-759, [doi](https://doi.org/10.1016/j.ejor.2014.04.036) | Block model of haul on the changing terrain, metaheuristics; does **not** choose the profile ([abstract](https://ideas.repec.org/a/eee/ejores/v238y2014i3p741-759.html)) | [A] |

**Plan line and 3D, gradient-based, derivative-free, graph and DP**

| Work | Method, variables, constraints | Test and result | Mark |
|---|---|---|---|
| Mondal, Lucet, Hare 2015, C&OR 64:130-138, [doi](https://doi.org/10.1016/j.cor.2015.05.018), [arXiv](https://arxiv.org/pdf/1507.02714) | Bilevel: PIs and radii in a corridor outside (NOMAD, HOPSPACK), vertical MILP inside; circular arcs only | 5 roads, 0.4–5 km, 5–22 PIs: 11–54 % below the initial line, mean 27 % (case T4) | [F] |
| Hirpa, Hare, Lucet, Pushak, Tesfamariam 2016, TR-C 65:61-78, [doi](https://doi.org/10.1016/j.trc.2016.01.016), [arXiv](https://arxiv.org/pdf/1602.01379) | Bi-objective: earthwork versus utility (length); three solvers with about 52,000 evaluations each; grade ≤ 15 %, R ≥ 20 m | forest road of about 1 km on 500 × 1000 m; 729–802 s; direct multisearch gave the best front | [F] |
| Pushak, Hare, Lucet 2016, EJOR 248(2):415-427, [doi](https://doi.org/10.1016/j.ejor.2015.07.039), [arXiv](https://arxiv.org/pdf/1508.03064) | Dijkstra/A* on a 10 × 10 × 1 m grid, several distinct corridors; **no heading or curvature in the state** | 320 × 160 × 195 nodes needed 82 GB and up to 28 h (MATLAB) | [F] |
| Casal, Santamarina, Vázquez-Méndez 2017, TR-C 74:261-274, [doi](https://doi.org/10.1016/j.trc.2016.11.019) | Plan line with clothoids, geometric model, gradient solver | behind paywall | [B] |
| Vázquez-Méndez, Casal, Santamarina, Castro 2018, "A 3D Model for Optimizing Infrastructure Costs in Road Design", CACAIE 33(5):423-439, [doi](https://doi.org/10.1111/mice.12350), [open copy](https://minerva.usc.gal/bitstreams/74620293-946a-4bcf-9494-6b426f8b34d3/download) | PIs, radii, clothoid angles, vertical vertices and curve parameters; land, clearing, pavement, maintenance, earthwork (no haul distance, no bridges); global search, then SQP | cases T1 and T2 | [F] |
| Vázquez-Méndez, Casal, Castro, Santamarina 2021, CACAIE 36(8):1056-1072, [doi](https://doi.org/10.1111/mice.12682), [open copy](https://minerva.usc.gal/bitstreams/e660ddeb-26ab-4390-9c8e-d0ecd168068e/download) | Random admissible plan lines as starts for a local solver | T2: 3.6 % and 19.9 % below their own 2018 results | [F] |
| Trietsch 1987, "A Family of Methods for Preliminary Highway Alignment", Transp. Sci. 21(1):17-25, [doi](https://doi.org/10.1287/trsc.21.1.17) | Family of grid searches for a piecewise-linear corridor line; no member dominates the others | – | [A] |
| Chew, Goh, Fwa 1989, TR-B 23(5):315-329, [doi](https://doi.org/10.1016/0191-2615(89)90008-8) | Plan and profile together as 3D cubic splines | two Singapore examples; numbers not obtained | [A] |
| de Smith 2006, CACAIE 21(1):24-38, [doi](https://doi.org/10.1111/j.1467-8667.2005.00414.x) | Distance transform with a grade limit; curvature only in later smoothing | – | [A] |
| Sushma, Maji 2020, CACAIE 35(8):818-831, [doi](https://doi.org/10.1111/mice.12534) | Modified RRT; yields number and position of PIs and radii | numbers not obtained | [A] |
| Zhang, Xu, Gao, Wang, Schonfeld, Zou, He 2024, "3D constrained Hybrid A*…", Autom. Constr. 166:105645, [doi](https://doi.org/10.1016/j.autcon.2024.105645) | State with position, heading, elevation, grade and element type | two mountain cases, minutes; costs within 1 % of commercial software | [S] |
| Abbasov, Gorbunova 2025, [arXiv 2503.10922](https://arxiv.org/abs/2503.10922) (preprint) | DP on a grid for delivery plus construction cost; no grade or curvature limits. Convergence is proved only if the lateral step shrinks faster than the forward step (Δ^(1+α), α > 0) | with α = 0 the cost stalled at 1.511; with α = 0.75 it reached 1.433 | [F] |

**Railways, learning methods and recent work.** Railway papers have smaller grades and dominant bridges and tunnels, so their savings do not transfer to a rural road.

| Work | Result | Mark |
|---|---|---|
| Li, Pu, Schonfeld et al. 2016, TR-C 68:549-565, [doi](https://doi.org/10.1016/j.trc.2016.05.010); 2017, CACAIE 32(8):691-709, [doi](https://doi.org/10.1111/mice.12280); Pu, Song, Schonfeld et al. 2019, CACAIE 34(11):972-990, [doi](https://doi.org/10.1111/mice.12475) | bidirectional and 3D distance transforms, the second with a GA for refinement; numbers not obtained | [B] |
| Wan, Pu, Schonfeld et al. 2024, CACAIE 39(2):242-263, [doi, open access](https://doi.org/10.1111/mice.13073) | presets large structures from landforms; 7.0 % and 17.5 % below the manual lines | [F] |
| Gao, Li, Gao, Schonfeld et al. 2022, CACAIE 37(1):73-92, [doi](https://doi.org/10.1111/mice.12694) | deep RL; 17.65 % below manual, 7.98 % below a distance transform ([record](https://eld.bl.uk/catalog/100166811899_0x000001)) | [A] |
| Gao, Yu, Chen, Gao, Bao, Wang 2026, "KGDRL-HAO", CACAIE 51:100231, [doi](https://doi.org/10.1016/j.cacaie.2026.100231) | knowledge-guided RL for highways; weighted cost 6.4 % lower ([record](https://research.chalmers.se/publication/554163)) | [A] |
| Han, Han, Ma et al. 2023, Autom. Constr. 151:104884, [doi](https://doi.org/10.1016/j.autcon.2023.104884); Liu, Zhou, Xie, Huang 2026, Autom. Constr. 191:107174, [doi](https://doi.org/10.1016/j.autcon.2026.107174) | BIM-based dual-objective design; RL for underground roads | [B] |
| Song, Schonfeld, Pu 2023, "A Review of Alignment Optimization Research for Roads, Railways and Rail Transit Lines", IEEE T-ITS 24(5):4738-4757, [doi](https://doi.org/10.1109/tits.2023.3235685) | best entry point for further papers | [B] |

Percentages "below manual" are not comparable between papers: each uses its own costs and its own manual line.

### 5.3 What is solvable to a proven optimum: the profile on a fixed plan line

**Variables.** Stations i = 1..n at s_i with ground height Z_i; joints σ_0 < … < σ_G fixed in advance. Per segment g three coefficients. Offset u_i > 0 is fill, u_i < 0 is cut. C_i cut volume (bank measure), F_i fill volume (compacted measure). (Sadhukhan et al. write V⁺ for cut and V⁻ for fill.)

**Profile** (linear; [Koch & Lucet 2010](https://doi.org/10.3934/jimo.2010.6.393), written out in [arXiv 2508.15953](https://arxiv.org/pdf/2508.15953)):

```
P_g(s) = a_g1 + a_g2 (s - σ_{g-1}) + a_g3 (s - σ_{g-1})²
continuity:   P_g(σ_g) = P_{g+1}(σ_g),   P'_g(σ_g) = P'_{g+1}(σ_g)
offset:       u_i = P_g(s_i) - Z_i                      (s_i in segment g)
grade:        g_min ≤ P'_g(σ_{g-1}) ≤ g_max  and  g_min ≤ P'_g(σ_g) ≤ g_max
curvature:    -1/(100 K_crest) ≤ 2 a_g3 ≤ 1/(100 K_sag)       (K in m per % of grade)
ends:         P(0), P'(0), P(S), P'(S) given
```

The grade is linear in s inside a segment, so checking the two joints is exact. With cubic pieces it is quadratic in s, which is why the argument stops at quadratic splines. The curvature line is my addition [D]; it is linear because 2a_g3 is the constant P″ of the segment.

**Volumes.** Three levels:

1. One rectangle per station: C_i − F_i = −A_i u_i, linear ([arXiv 2508.15953](https://arxiv.org/pdf/2508.15953)).
2. Slabs (horizontal layers of thickness h_k and plan area A_1 < A_2 < …): for each layer m, F_i ≥ Σ_{k<m} A_k h_k + A_m (u_i − Σ_{k<m} h_k), F_i ≥ 0, and the same for cut. The UBC papers carry an integer for the active layer and call it a MILP. **With increasing areas the maximum of these lines is convex, so the integers are not needed: a plain LP is enough [D].**
3. Trapezoid of length L_i with side angles α, β: C_i ≥ −A_i u_i + ½ L_i (cot α + cot β) u_i² for u_i ≤ 0, and the same for fill: convex quadratic, hence QCQP or SOCP ([Momo et al. 2023](https://doi.org/10.1111/mice.12879), form taken from [arXiv 2508.15953](https://arxiv.org/pdf/2508.15953)).

**Is the area convex on real cross slopes? Yes, with a fixed template [D].** The cut area is ∫ max(0, ground(x) − z − t_c(x)) dx and the fill area is ∫ max(0, z − t_f(x) − ground(x)) dx, where t is the rise or drop of the side slope outside the platform. Each integrand is a maximum of zero and a line in z, so both areas are convex in the road height z for any ground line. A test with 60 random ground lines and 61 heights each showed no negative second difference. Practical result: tabulate C(z) and F(z) per station from the terrain model, and use tangents or chords as LP rows. Average-end-area volumes keep the property, because they are positive sums.

**Haul.** On a line of stations it is a min-cost flow, so an LP. One haul class:

```
M_{i+1} = M_i + κ_i C_i + B_i - F_i - W_i          (κ: bank to compacted; B borrow, W waste)
t_i ≥ M_{i+1},  t_i ≥ -M_{i+1}
min Σ c_cut C_i + c_fill F_i + c_bor B_i + c_waste W_i + c_haul Σ d_i t_i
```

Several haul classes (dozer, scraper, truck) need, per class h, separate right-going and left-going flows with a loading cost ℓ_h and a unit cost c_h; cost = Σ ℓ_h·load + c_h·d·flow (multi-haul QNF, [arXiv 1701.01768](https://arxiv.org/pdf/1701.01768)). With their figures (ℓ = 0 / 0.6 / 2.6 $/m³; c = 0.008 / 0.004 / 0.002 $/m³/m) the classes change at 150 m and 1000 m [D]. A constant swell or shrink factor stays linear (same paper).

**When integers are needed**

| Feature | Why | Source |
|---|---|---|
| Blocks (river, cliff) that open only after earth has been moved | binary y_{k,t} per block and time step, flows across a closed block forced to 0; n_b + 1 time steps are enough | [arXiv 1701.01768](https://arxiv.org/pdf/1701.01768) |
| Access roads or pits with an opening cost | fixed charge | [D] |
| Bridge or tunnel instead of earthwork | minimum of two convex costs is not convex; one binary per section or per candidate structure | [D] |
| Free choice of the joints, or a minimum length per vertical curve | choice of which joints exist; with fixed joints no closer than L_min each parabola is long enough | [D] |
| Several materials | the top-layer volume alone is a difference of convex functions. If deeper layers cost more, the **total** cost c_1 A_1 + (c_2 − c_1) A_2 is still convex (checked with 4 and 20 $/m³); if deeper layers are cheaper, as in case T1, or need separate haul balances, it is not | [arXiv 2508.15953](https://arxiv.org/pdf/2508.15953); cost remark [D] |

**What else breaks convexity**

- *The relaxation C ≥ f(u) can be slack.* If borrow costs more than extra digging, the solver "digs" more than the section needs. Physically this is a widened cut. Check C = f(u) after the solve; report slack as a borrow pit in the cut, or limit it [D].
- *Grade-dependent sight distance.* With SSD = 0.278 V t + V²/(254 (a/9.81 + G)) and K = SSD²/658 (metric AASHTO form, [M]; the principle is in the [TxDOT manual](https://www.txdot.gov/manuals/des/rdw/chapter-4--basic-design-criteria/4-11-sight-distance.html) [S]) the limit 1/K(G) is a concave function of G at 60 km/h, but no longer on the whole range ±12 % at 80 and 100 km/h [D]. At 80 km/h K for a crest goes from 25 (level) to 34 (−8 %). Use the worst grade of the segment as a constant, or iterate. British Columbia's forest road guide uses K = SSD²/(200(√h₁+√h₂)²) without a grade term and gives [ready tables](https://www2.gov.bc.ca/assets/gov/farming-natural-resources-and-industry/natural-resource-use/resource-roads/engineering-manual/vertical_curve_details_from_forest_road_engineering_guidebook_pdf_610kb.pdf) [F].
- *Template that changes with height* (benches, walls, "first daylight" rule, ditch only in cut): the area may jump; the convexity argument then fails [D].
- *Moving the plan line* changes Z_i, all areas and all distances: non-convex.

**Consequences for the program [D].** (a) The LP value is a lower bound for the MILP on the same plan line and stations, so a gap can be printed. (b) A lattice search finds the exact optimum of its own graph only if the cost is additive over edges. Haul is not: it depends on the mass balance so far. Either put the mass ordinate into the state, or price haul with a fixed rate per m³ in the search and let the LP do the real balance. (c) "Optimal on the lattice" is not "optimal road": see the step-size condition of Abbasov & Gorbunova above. (d) A simple global lower bound is the straight distance times the cost per metre with zero earthwork.

### 5.4 Tools

All savings in this table are **vendor claims**, measured against an engineer's or an initial design.

| Tool | What it does | Published savings | State |
|---|---|---|---|
| Trimble Quantm | plan and profile, many alternatives; earthwork, walls, culverts, bridges, tunnels, land ([help](https://quantmhelp.trimble.com/introduction)) | 5–15 % of construction cost in an old [brochure](https://de.slideshare.net/billlazaris96/quantm-desktop-english) [S] | still [offered](https://www.trimble.com/en/products/quantm) |
| Softree Optimal (add-on to RoadEng), developed with UBC according to its own [case study](http://www.softree.com/download_file/70/230) | profile (cut, fill, haul); plan line by moving PIs ([page](http://www.softree.com/optimization)) | [Salmon Arm](http://www.softree.com/download_file/317/0): 2 km haul road, 240,310 → 210,380 $ (−12.4 %); profile 1.5 min, plan 8 min. [Franklin County](http://www.softree.com/download_file/70/230): 2 miles, profile only, 521,660 → 400,040 $ (−23.3 %; cut −22.0 %, fill −22.7 %, haul −34.3 %), 22 s [F] | sold; the vendor calls it patented (patent number not found) |
| Autodesk InfraWorks | profile and corridor optimisation; earthwork, bridges, pits, areas to avoid ([2016 help](https://help.autodesk.com/cloudhelp/2016/ENU/InfraWorks-RoadsandHighways/files/GUID-4CDA03BB-E75F-463D-B925-0B35554B4C83.htm)) | none found | was a paid cloud job, now [runs locally](https://help.autodesk.com/cloudhelp/ENU/IW-New/files/WhatsNewInAutodeskInfraWorks/WN_Geometry_Optimization_27.md.html) (undated page) |
| Autodesk Civil 3D Grading Optimization | shapes surfaces for smoothness, grading and drainage limits ([help](https://help.autodesk.com/cloudhelp/ENG/C3DGO-Help/files/about.html)); **not** an alignment optimiser | none found | current |
| Bentley OpenRoads ConceptStation | balances cut and fill for a profile ([readme](https://docs.bentley.com/LiveContent/web/OpenRoads%20ConceptStation%20Help-v16/en/Readme.html)); no alignment optimiser found | none found | last build seen: Dec 2022 |

**Patents to read before the design is fixed.** Both belong to Autodesk and are listed as active by Google Patents. The claims below are paraphrased from an automated summary of the patent pages; this is not a legal assessment.

| Patent | Main steps of claim 1 | Estimated expiry |
|---|---|---|
| [US 9,477,789 B2](https://patents.google.com/patent/US9477789B2/en), "Road design optimization" | first vertical intersection points from the ground profile by **dynamic programming**; earthwork and haul cost; then reduce the cost by changing their height, position and curve lengths | 2034-04 |
| [US 10,606,962 B2](https://patents.google.com/patent/US10606962B2/en), "Horizontal optimization of transport alignments" | terrain in a grid with raster layers; **cheapest path on a grid graph**; smoothing with curvature; fitting an alignment to that path with a similarity and penalty function; optimising it with the raster layers (another claim names CMA-ES) | 2037-07 |

The second one is close to "lattice search, then continuous optimisation". A search whose states already contain heading and curvature, followed directly by optimisation of the curve parameters without a separate smoothing and path-fitting step, differs in the listed steps [D]; whether that is enough is a question for a patent lawyer.

Open source (GitHub, 2026-12-23): [3D-CHA](https://github.com/zhangtianlong-git/3D-CHA-for-3D-road-design) (Python, **no licence**, last push 2024-02, so the code may be read but not reused), [mountain_road_optimizer](https://github.com/GirishPaste/mountain_road_optimizer) and [RoadOptimizer](https://github.com/YonInsights/RoadOptimizer) (no licence, no stars), [QCT-Road-Design-Suite](https://github.com/QCivilTools/QCT-Road-Design-Suite) (QGIS, no optimiser), [CorridorRoad](https://github.com/ganadara135/CorridorRoad) (FreeCAD, LGPL-2.1-or-later, no optimiser). **I found no maintained alignment optimiser with an open licence.**

### 5.5 Test cases with numbers

There is **no public benchmark**. The UBC data come from Softree and are not public ([arXiv 2508.15953](https://arxiv.org/pdf/2508.15953) says so for its commercial data). Usable cases, best first:

**T1, analytic terrain** (Vázquez-Méndez et al. 2018, [open copy](https://minerva.usc.gal/bitstreams/74620293-946a-4bcf-9494-6b426f8b34d3/download)). From a = (0.25, 1) to b = (4, 2) km. Terrain in km, as coded in the [3D-CHA repository](https://github.com/zhangtianlong-git/3D-CHA-for-3D-road-design), which credits this paper:

```
h(x,y) = 1 + Σ_{i=1..5} max(q_i, qmin_i)²
q_i    = d_i ( l_i² - ((x - s1_i)/m_i)² - ((y - s2_i)/n_i)² )
s1 = 1, 2.5, 3.8, 1.75, 2.5     s2 = 1.5, 3.1, 1.3, -0.25, 2     l = 1, 1, 1, 0.75, 1
m  = 0.5, 1, 2, 1, 10           n  = 1, 1.5, 0.5, 1, 10          d = 0.3, 0.4, 0.3, 0.5, 0.8
qmin = 0, 0, 0, 0, 0.7          domain [-1, 6] × [-2, 6] km
```

Check values [D]: h(a) = 1.56475, h(b) = 1.61152, highest point 1.7859 near (2.5, 3.01).

| Item | Value |
|---|---|
| Design | 80 km/h, R ≥ 250 m, clothoids 70–108 m, tangents 222–1321 m, grade 0.5–5 %, vertical curve radius ≥ 5,400 m, 3 turns and 4 grade changes |
| Per area | pavement 550/15.15 €/m², maintenance 100/15.15 €/m², clearing 0.6 €/m², land 7 €/m² with 3 m extra on each side |
| Earthwork | cut 5 €/m³ (top 3 m), 2 €/m³ below; reuse 1.1, borrow 4.5, waste 2.0 €/m³; no haul distance |
| **Best published** | **3,627,956 €** (PSwarm + SQP, 1,023 s), length 4,187 m |
| Other solvers | NOMAD + SQP 3,628,025; multistart SQP 3,689,451; GA + SQP 3,848,263; NOMAD alone 3,924,969 |
| Split | land 798,089; clearing 53,361; pavement 2,302,758; maintenance 418,683; cut 37,228; fill 15,441; borrow 97; waste 2,299 |
| Lower bound [D] | 3,881 m × 807.14 €/m = 3,132,546 €; the best value is 15.8 % above it |

Earthwork is only 1.5 % of this total, and because the deeper cut is cheaper than the top 3 m its cost is not convex in the road height [D]. The case tests length and constraints, not mass haul. A program that also allows more turns may legally beat the published value.

**T2, Monterroso bypass, N-640, Spain** (same authors). UTM (593832, 4738293) to (597295, 4738941), same unit costs. 2018: north 3,990 m, 3,910,831 €; south 4,449 m, 4,860,027 €. 2021, [600 random starts](https://minerva.usc.gal/bitstreams/e660ddeb-26ab-4390-9c8e-d0ecd168068e/download): north 3,950 m, **3,769,736 €**; south 3,912 m, 3,891,487 €; middle 4,011 m, 4,063,922 €. Terrain and land data must be obtained separately.

**T3, Brookeville bypass, Maryland** ([thesis](https://api.drum.lib.umd.edu/server/api/core/bitstreams/8c7e9ad7-a674-4eed-89f7-e4bf9255d14d/content), [state report 2005](https://rosap.ntl.bts.gov/view/dot/31212/dot_31212_DS1.pdf)). End points 1.22 km apart, 50 mph, two lanes (40 ft), grade ≤ 5 %, cut 35 $/yd³, fill 20 $/yd³, length cost 400 $/ft, land 0–14 $/ft². Best **4,328,432 $** (5 PIs, 4,302 ft, 300 generations, 4.4–5.0 h on a Pentium 4), 4,301,307 $ after 1,000 generations. Notes: the land map is not published in usable form; the thesis converts 400 $/ft to 656 $/m, but it is 1,312 $/m, and 400 × 4,302 ft reproduces its length cost [D]. The 2005 report shows the effect of the terrain grid: 40 ft cells 4.63 M$, 80 ft 6.18 M$, 120 ft 6.32 M$.

**T4, relative results only.** Mondal et al. ([arXiv](https://arxiv.org/pdf/1507.02714)), NOMAD, terrain not public:

| Road | Length m / PIs | Start → best $ | Saving | Evaluations, time |
|---|---|---|---|---|
| A | 358 / 8 | 1,897 → 1,361 | 28 % | 2,073, 1,445 s |
| B | 4,000 / 5 | 17,036 → 15,198 | 11 % | 2,528, 1,770 s |
| C | 5,013 / 14 | 87,829 → 69,621 | 21 % | 37,165, 45,647 s |
| D | 1,156 / 22 | 31,031 → 14,418 | 54 % | 90,535, 47,613 s |
| E | 721 / 9 | 8,054 → 6,498 | 19 % | 11,101, 5,588 s |

**T5, unit costs for haul tests** ([arXiv 1701.01768](https://arxiv.org/pdf/1701.01768)): excavation 4 / 4 / 20 / 4, embankment 2 / 2 / 1.8 / 2 $/m³ for four materials, haul classes as in 5.3. Objective values are not published.

Recommendation: use T1 as the regression case with a tolerance, add a synthetic ridge or valley case where the optimum is known by construction, and prove the LP part against a brute-force profile search on few stations.

## 6. Numerics of clothoids

Conventions here: angles in radians, x forward, y to the left, κ > 0 turns left, θ(s) = θ₀ + κ₀ s + ½ κ′ s², κ(s) = κ₀ + κ′ s. All numbers marked [D] come from my own scripts (Python, double precision).

### 6.1 Fresnel integrals and point evaluation

Position: x(s) = x₀ + ∫₀ˢ cos θ(t) dt, y(s) = y₀ + ∫₀ˢ sin θ(t) dt. In the π/2 convention C(z) = ∫₀ᶻ cos(πt²/2) dt, S(z) = ∫₀ᶻ sin(πt²/2) dt, both → ½ ([DLMF 7.2](https://dlmf.nist.gov/7.2)). For a spiral that starts with κ = 0 and A² = RL: x = A√π·C(s/(A√π)), y = A√π·S(s/(A√π)) [D].

| Method | Facts | Source |
|---|---|---|
| Power series | C(z) = Σ (−1)ⁿ (π/2)²ⁿ z⁴ⁿ⁺¹ / ((2n)!(4n+1)); S(z) = Σ (−1)ⁿ (π/2)²ⁿ⁺¹ z⁴ⁿ⁺³ / ((2n+1)!(4n+3)); good for small z, cancels for large z | used and checked [D] |
| Auxiliary functions | C = ½ + f sin(πz²/2) − g cos(πz²/2), S = ½ − f cos(πz²/2) − g sin(πz²/2); f, g smooth | [Cephes source](https://sources.debian.org/src/python-scipy/1.1.0-7/scipy/special/cephes/fresnl.c) |
| Heald 1985 | short rational forms, maximum error from about 1.7e-3 down to 4e-8: too coarse for a reference, fine for drawing | [Math. Comp. 44:459-461](https://doi.org/10.1090/S0025-5718-1985-0777277-6) [S]; corrigendum 46 (1986) 771 |
| Cody 1968 | rational Chebyshev forms for C, S on [0, 1.2] and [1.2, 1.6], f, g beyond; up to 19 digits | [Math. Comp. 22:450-453](https://doi.org/10.1090/S0025-5718-68-99871-2), described in [DLMF 7.24](https://dlmf.nist.gov/7.24) |
| Cephes `fresnl` | switches at z² = 2.5625; stated relative error about 2e-15 on [0, 10] | [source](https://sources.debian.org/src/python-scipy/1.1.0-7/scipy/special/cephes/fresnl.c) |
| `scipy.special.fresnel` | π/2 convention; returns **(S, C)** in this order | [documentation](https://docs.scipy.org/doc/scipy/reference/generated/scipy.special.fresnel.html) |

**Recommended evaluation for roads: Gauss–Legendre quadrature of cos θ and sin θ, no Fresnel function at all [D].** Error in metres for a 100 m spiral from κ = 0 with end angle θ:

| Nodes | θ = 0.16 | θ = 0.5 | θ = 1.0 | θ = π/2 | θ = π |
|---|---|---|---|---|---|
| 5 | 1.3e-10 | 5.4e-08 | 2.8e-06 | 4.1e-05 | 2.8e-03 |
| 8 | 4e-14 | 2e-14 | 3.3e-12 | 2.0e-10 | 1.4e-07 |
| 12 | 1e-14 | 7e-14 | 5e-14 | 9e-14 | 5e-14 |

It works unchanged for lines, arcs and spirals, has no special case at κ′ = 0, and derivatives with respect to κ₀ and κ′ are integrals of the same kind. Split a segment when the total angle exceeds about π.

**κ′ near zero.** The closed form shifts the argument by κ₀/κ′ and subtracts two nearly equal Fresnel values. For κ₀ = 1/300, s = 100 m its error was 3e-12 m at κ′ = 1e-7, 1.4e-9 m at 1e-10, 1.9e-7 m at 1e-12 and 5.9e-5 m at 1e-14 m⁻² [D]. Bertolazzi and Frego avoid this with a series in a = κ′s² (section 6.3).

### 6.2 Surveying formulas and worked example

Formulas as in the [Montana road design manual, appendix H](https://mdt.mt.gov/other/webdata/external/cadd/RDM/23-RDM-AppendixH-Horiz-Vert-Eqn.pdf) [F] (feet and degrees there), rewritten in radians. L spiral length, R radius, Δ total deflection:

```
θs = L/(2R)        A² = R L        θ(l) = θs (l/L)²
X  = L (1 - θs²/10 + θs⁴/216 - θs⁶/9360 + …)
Y  = L (θs/3 - θs³/42 + θs⁵/1320 - θs⁷/75600 + …)
p  = Y - R (1 - cos θs)  ≈ L²/(24R)          k = X - R sin θs  ≈ L/2
Ts = (R + p) tan(Δ/2) + k                    Es = (R + p)/cos(Δ/2) - R
Δc = Δ - 2θs ≥ 0      Lc = R Δc              total = Lc + 2L
long tangent = X - Y/tan θs                  short tangent = Y/sin θs
```

General terms: X/L = Σ (−1)ⁿ θs²ⁿ/((2n)!(4n+1)), Y/L = Σ (−1)ⁿ θs²ⁿ⁺¹/((2n+1)!(4n+3)) [D].

**Example: R = 250 m, L = 80 m, Δ = 40° [D].**

| Quantity | Value | Quantity | Value |
|---|---|---|---|
| θs | 0.16 rad = 9.167325° | p | 1.0656920 m (L²/24R: 1.0666667) |
| A | 141.421356 m | k | 39.9658909 m (L/2: 40) |
| X | 79.7954426 m | Ts | 131.3463296 m |
| Y | 4.2588711 m | Es | 17.1785288 m |
| Δc | 21.665351° | Lc | 94.5329252 m |
| long tangent | 53.4050265 m | short tangent | 26.7318545 m |
| chord | 79.9090148 m | total length | 254.5329252 m |

Cross-checks:

| Method | X | Y |
|---|---|---|
| Series, 2 terms | 79.7952000000 | 4.2588647619 |
| Series, 3 terms | 79.7954427259 | 4.2588711169 |
| Series, 8 terms | 79.7954425826 | 4.2588711141 |
| Simpson, 20,000 steps | 79.7954425826 | 4.2588711141 |
| Gauss, 6 nodes | 79.7954425826 | 4.2588711141 |
| Fresnel, C(0.3191538) = 0.3183377583, S = 0.0169904375 | 79.7954425826 | 4.2588711141 |

Integrating spiral + arc + spiral gives the end point (231.96345560, 84.42779328), equal to Ts(1 + cos Δ), Ts sin Δ within 1e-12 m, and the heading 40°. The cubic parabola X³/(6RL) gives 4.23402 m, 25 mm off.

### 6.3 G1 fitting (two points, two headings)

Source: Bertolazzi, Frego, "G1 fitting with clothoids", Math. Meth. Appl. Sci. 38(5):881-897, 2015, [doi](https://doi.org/10.1002/mma.3114), [preprint](https://arxiv.org/pdf/1305.6644) [F]. Define

```
X_k(a,b,c) = ∫₀¹ τᵏ cos(½aτ² + bτ + c) dτ       Y_k: the same with sin
r, φ = polar form of (x1-x0, y1-y0)      φ0 = ϑ0 - φ,  φ1 = ϑ1 - φ, both wrapped to (-π, π]
δ  = φ1 - φ0
solve  g(A) = Y_0(2A, δ-A, φ0) = 0         g'(A) = X_2 - X_1   (same arguments)
L  = r / X_0(2A, δ-A, φ0)      κ0 = (δ-A)/L      κ' = 2A/L²
```

Starting values: A = 3(φ0+φ1); or, with u = φ0/π, v = φ1/π, A = (φ0+φ1)(3.070645 + 0.947923 uv − 0.673029 (u²+v²)); or (φ0+φ1)(2.989696 + uv(0.71622 − 0.458969 uv) + (u²+v²)(−0.502821 + 0.26106 uv) − 0.045854 (u⁴+v⁴)).

- **Uniqueness**: the paper shows that exactly one root lies in an explicit interval |A| ≤ A_max = |δ| + 2θ_max(1 + √(1 + |δ|/θ_max)), θ_max = max(0, π/2 + sign(φ1) φ0), and that it gives L > 0; the case φ0 = −φ1 = ±π is excluded. The equation has infinitely many other roots outside, so keep the iteration inside this interval (bisection as fallback [D]).
- **Convergence**: a numerical statement, not a proof for Newton from the guess. On a 1024 × 1024 grid with tolerance 1e-10 they need at most 5, 4 and 4 iterations for the three guesses. My own check on 41 × 41 angles: at most 4, 3 and 2 iterations, end-point error below 1e-10, all L > 0 [D]. I count Newton updates, so the difference may be only the way of counting.
- **Small a = κ′s²**: they expand X_k, Y_k in powers of a over the momenta X_k(0,b), Y_k(0,b); for |a| < 1e-4 two correction terms give an error below 6.3e-18. The upward recurrence for X_k(0,b) is unstable for small b; they use a Lommel series. Quadrature of the momenta avoids both cases; I used 48 Gauss nodes per piece [D].
- Test case 1 of the paper, (5,4), π/3 → (5,6), 7π/6: κ0 = −0.538377579, κ′ = 1.049789765, L = 2.804275502 [D]. Recovering the spiral of 6.2 from its end points gave κ′ = 5.000000000e-05 and L = 80.0000000000 [D].

For a road, G1 fitting leaves curvature free at the ends, so a chain of G1 pieces has curvature jumps. Build the plan line from line–spiral–arc–spiral elements and use G1 or G2 fitting to connect lattice states.

**G2 fitting** (curvature also given): Bertolazzi, Frego 2018, "On the G² Hermite Interpolation Problem with clothoids", J. Comput. Appl. Math. 341:99-116, [doi](https://doi.org/10.1016/j.cam.2018.03.029). One clothoid is not enough; they use three arcs, 8 equations in 10 unknowns, and report at most 5 Newton iterations in the tests ([record](https://iris.unitn.it/handle/11572/210452) [A]).

**Implementations**

| Library | Licence | Content |
|---|---|---|
| [Clothoids](https://github.com/ebertolazzi/Clothoids) (Bertolazzi, Frego; C++, MATLAB, Python) | BSD 2-Clause | G1, G2, splines, intersection, distance; pushed 2026-12-07; described in [Rend. Sem. Mat. Torino 76(2):47-56, 2018](https://seminariomatematico.polito.it/rendiconti/76-2/47.pdf), which lists offset curves as future work |
| [PyClothoids](https://github.com/phillipd94/PyClothoids) | MIT, [wraps](https://pyclothoids.readthedocs.io/en/latest/about.html) the library above (BSD) | G1 and more from Python |

Alternative for evaluation only: ODE integration, Vázquez-Méndez, Casal 2016, "The Clothoid Computation: A Simple and Efficient Numerical Algorithm", J. Surv. Eng. 142(3):04016005, [doi](https://doi.org/10.1061/(ASCE)SU.1943-5428.0000177) [A].

### 6.4 Offset curves (lane edges, shoulders)

With d > 0 to the **left** and κ > 0 for left turns [D]:

```
Q(s) = P(s) + d n(s)       heading unchanged       ds_offset = |1 - d κ| ds
κ_offset = κ / (1 - d κ)   length = L - d Δθ       (Δθ = total turning, as long as 1 - dκ > 0)
```

With d to the right the sign changes: κ/(1 + dκ). The curve has a cusp where dκ = 1, that is when the offset reaches the radius on the inner side. It is **not** a clothoid: its curvature as a function of its own arc length has a square-root form, κ ∝ (s − s₀)^(−1/2) + constant ([Levien, Uguray 2024](https://arxiv.org/pdf/2405.00127) [F], who credit Wieleitner 1907).

Check on the spiral of 6.2 [D]: d = 3.5 m gives length 79.440 m (polyline 79.439999), d = −3.5 m gives 80.560 m; curvature at s = 60 m: 0.003031834 by three points and by the formula. At d = 10 m the curvature in the middle of the offset curve is 3.1 % below the straight-line value, so replacing the edge by a clothoid is an approximation. Evaluate edges as P + d·n and never fit them.

### 6.5 Closest point on a clothoid

- Stationary points solve F(s) = (P(s) − q)·T(s) = 0 with F′(s) = 1 + κ(s)(P(s) − q)·N(s); Newton can fail where F′ ≤ 0, i.e. when q lies at or beyond the centre of curvature [D].
- Frego, Bertolazzi 2019, "Point-Clothoid Distance and Projection Computation", SIAM J. Sci. Comput. 41(5):A3326-A3353, [doi](https://doi.org/10.1137/18M1200439) [B] is the reference algorithm.
- **Contradiction:** [Ye, Ge, Cheng 2026](https://arxiv.org/pdf/2609.10179) (preprint) [F] show that its assumption of one local minimum is wrong: a piece without inflection and with at most 2π turning can have two minima and up to three stationary points, always in the order min–max–min. Its candidate search still finds the right answer.
- Resulting procedure: split at the inflection (s = −κ₀/κ′) and at 2π turning; start Newton from s = 0 if F(0) < 0 and from s = L if F(L) > 0; compare both results with both ends; if neither test fires, the nearest point is an end. Use bisection if Newton leaves the piece.
- For many terrain points it is cheaper to go the other way: walk along the stations and sample across the road [D].

### 6.6 Pitfalls

| Pitfall | Remedy |
|---|---|
| Degrees in series or formulas; the Montana manual mixes both | radians everywhere, convert only for output |
| (S, C) order in scipy; π/2 convention versus ∫cos t² dt | test with C(1) = 0.7798934, S(1) = 0.4382591 [D] |
| Sign conventions: left/right, clockwise azimuth versus mathematical angle | one convention in the core; test a left and a right curve |
| Heading differences near ±π | wrap φ0 and φ1, not ϑ0 and ϑ1 |
| κ′ → 0 or L → 0 | quadrature form, no division by κ′ |
| Two-term series on long spirals | the error grows fast with θs; see the node table in 6.1 |
| θs > π/2, or Δ < 2θs | the formulas for Ts and Es still compute but the curve is not usable; reject Δc < 0 |
| Reverse curve (κ changes sign) | the sum of both tangent lengths must fit between the PIs; the offset cusp is possible on each side in turn |
| Clothoid as polyline on a web page | chord error ≈ κh²/8: for 1 cm h ≤ 4.5 m at R = 250 m, 1.5 m at R = 30 m [D]. Choose h from the largest curvature, include all element ends, and take stationing from s, not from chord sums |
| Finite differences of positions for curvature | use κ₀ + κ′s analytically |

## 7. Where sources contradict each other

| Topic | One side | Other side | What to do |
|---|---|---|---|
| Spirals | WSDOT, Iowa, Indiana: not on new roads, or rarely | British Columbia: standard; North Carolina: required on major arterials; Montana: from e = 7 % | profile switch (1.6) |
| Relative gradient above 50 mph | Montana and WSDOT fall from 0.50 to 0.45 % at 60 mph | TxDOT stays at 0.50 % [Q] | use the WSDOT table |
| Relative gradient below 30 mph | WSDOT lengths imply 0.70 to 0.78 % | TxDOT 0.73 to 0.89 % [Q] | use the WSDOT table |
| Grade and sight distance | Montana: ignore upgrades, do not interpolate | WSDOT: use both directions from 3 %, interpolate or calculate | calculate, downhill governs |
| Object height for crests | AASHTO and WSDOT 2.0 ft | BC low-volume 0.15 m, K about double at 80 and 90 km/h | keep the tables apart |
| Friction below 60 km/h | AASHTO 0.28 to 0.19 at 30 to 50 km/h | BC/TAC 0.17 to 0.16 | radius at 40 km/h and 8 %: 41 m against 50 m |
| Passing distance | US 600 ft (183 m) at 40 mph | BC 350 to 410 m at 50 to 60 km/h | US table for US sites |
| Maximum grade in mountains, 40 mph | WSDOT rural table 8 % | AASHTO local road 13 %, collector 10 %, BC low-volume 13 to 14 % | the WSDOT table is the arterial row; choose by road class |
| Superelevation maximum | WSDOT prefers the 10 % chart | Montana, TxDOT, BC: 6 to 8 %; WSDOT itself 6 % with regular snow | 8 %, and 6 % in snow |
| Low speed (45 mph and below) | method 5 (Montana, WSDOT charts) | method 2 (South Carolina, partly Iowa) | method 5 |
| Curve length for small angles | Montana: longer curves for smaller angles | Indiana also has a table with the opposite trend (100 to 500 ft) | soft rule |
| Cut and fill slopes | Montana 5:1 to 1.5:1 by height | South Carolina 2:1 in cut at any height; BC 1.5:1; geotechnical manual by soil | input, with Montana as default |
| Curve correction of volumes | Montana: off | Federal Lands office: on [X] | on, and say so |
| Excavation price | Montana, Texas, Nebraska: 8 to 13 $/yd³ for large quantities | small jobs in Washington: 16 to 90 $/yd³ | price as a function of quantity, or a range |
| `dir` in LandXML | schema: counter-clockwise from north | Civil 3D and OpenRoads files: counter-clockwise from east | leave it out (3.4) |
| Moreb 2009 on spline profiles | linear for any spline | Koch and Lucet 2010: only up to quadratic | quadratic pieces (5.3) |
| Integers for side slopes | published as integer programs | own proof: a plain linear program is enough when layer areas increase | test against brute force (5.3) |
| Nearest point on a clothoid | Frego and Bertolazzi 2019: one local minimum | Ye et al. 2026: two are possible | two starts (6.5) |

## 8. What is not verified

**Design criteria**

- AASHTO documents were not read. Method 5, metric friction, running speeds and the spiral limits a, p and C are from memory. Method 5 and the friction values are confirmed by the tables they reproduce; the spiral limits are not.
- The critical-length curve is a figure in every free source. Only one point on it is readable (4 %, 1,200 ft).
- The Federal Lands manual (PDDM), the Forest Service handbook FSH 7709.56, the AASHTO low-volume guide and the free FHWA pages could not be read. No US standard for hairpins was found; the numbers in 1.16 come from an FAO manual through a summarising reader.
- TxDOT, FAO, Missouri and Kentucky numbers went through a summarising reader. Kentucky's table was confirmed for rural local and collector roads by North Carolina's text, except the 35 mph column of the local table.
- Tables taken from PDF text (WSDOT clear zone, Montana slopes, WSDOT rock ditches) were assigned to columns by their position. Compare them once with the printed page. One Montana cell (local roads, fill above 30 ft) is unclear.
- Montana states no year on the chapters read; "2026" comes from its web listing.
- WSDOT changes the Design Manual every year. The links always serve the newest edition, so store the edition with each rule.

**Earthwork and costs**

- No public price for rock excavation on roads, for overhaul, or for rock tunnels after 2020 was found. The starting values in 2.6 are a choice.
- Washington bid prices come from five small jobs. WSDOT also publishes a unit bid analysis; it was not read.
- Shrink and swell values rest on one table from 1983.

**Data, LandXML, prior art**: see 4.8, the "Checked" list in 3.13, and the marks in section 5. The most important points:

- No file has been imported into Civil 3D or OpenRoads, and nothing was validated against the complete official schema.
- The sign of `FullSuperelev` rests on a Japanese standard and one open-source reader.
- No elevation tile was opened: windowed reads, browser access (CORS) and nodata values are untested.
- Design speeds of the three real roads are unknown; radii are estimates from 1:24,000 line work.
- The patent claims were read as an automated summary only.

**Steps only the project owner can take**

1. Have the two Autodesk patents checked (5.4).
2. Ask WSDOT for the Horizontal and Vertical Alignment Report of the chosen sections, and for a reuse statement on its road geometry (4.5).
3. Import the sample file into Civil 3D and OpenRoads.

[rd-w1210]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1210.pdf
[rd-w1220]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1220.pdf
[rd-w1231]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1231.pdf
[rd-w1239]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1239.pdf
[rd-w1240]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1240.pdf
[rd-w1250]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1250.pdf
[rd-w1260]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1260.pdf
[rd-w1270]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1270.pdf
[rd-w1600]: https://wsdot.wa.gov/publications/manuals/fulltext/m22-01/1600.pdf
[rd-lag]: https://wsdot.wa.gov/publications/manuals/fulltext/M36-63/Lag42.pdf
[rd-mt3]: https://www.mdt.mt.gov/other/webdata/external/cadd/RDM/03-RDM-CH3-Horizontal-Alignment.pdf
[rd-mt4]: https://mdt.mt.gov/other/webdata/external/cadd/RDM/04-RDM-CH4-Vertical-Alignment.pdf
[rd-mtb]: https://ftp.mdt.mt.gov/other/webdata/external/cadd/RDM/STANDARDS/BASELINE-CRITERIA-PRACTITIONERS-GUIDE.pdf
[rd-mth]: https://mdt.mt.gov/other/webdata/external/cadd/RDM/23-RDM-AppendixH-Horiz-Vert-Eqn.pdf
[rd-tx47]: https://www.txdot.gov/manuals/des/rdw/chapter-4--basic-design-criteria/4-7-horizontal-alignment.html
[rd-tx48]: https://www.txdot.gov/manuals/des/rdw/chapter-4--basic-design-criteria/4-8-vertical-alignment.html
[rd-tx51]: https://www.txdot.gov/manuals/des/rdw/chapter-5--local-roads--4r-/5-1-design-considerations.html
[rd-tx61]: https://www.txdot.gov/manuals/des/rdw/chapter-6--collectors--4r-/6-1-design-considerations.html
[rd-bc3]: https://www2.gov.bc.ca/assets/gov/driving-and-transportation/transportation-infrastructure/engineering-standards-and-guidelines/highway-design-and-survey/tac/tac-2019-supplement/bctac2019-chapter-0300.pdf
[rd-bc5]: https://www2.gov.bc.ca/assets/gov/driving-and-transportation/transportation-infrastructure/engineering-standards-and-guidelines/highway-design-and-survey/tac/tac-2019-supplement/bctac2019-chapter-0500.pdf
[rd-ia]: https://ia.iowadot.gov/local_systems/publications/im/3210.pdf
[rd-iaA]: https://iowadot.gov/media/14134/download
[rd-ia2a]: https://iowadot.gov/design-manual/chapter-2-alignments/2a-horizontal-alignment
[rd-nc]: https://connect.ncdot.gov/projects/roadway/roadway%20design%20manual/01.%20general%20design.pdf
[rd-in]: https://secure.in.gov/indot/design-manual/files/Ch43_2012.pdf
[rd-wi]: https://wisconsindot.gov/rdwy/fdm/fd-11-10-e0501.pdf
[rd-sc]: https://www.scdot.org/business/pdf/roadway/revisedChapters/Chapter%2014%20Local%20Roads%20and%20Streets.pdf
[rd-mo]: https://epg.modot.org/index.php/230.1_Horizontal_Alignment
[rd-ky]: https://kykp.gov/?p=23524
[rd-fao2]: https://www.fao.org/4/t0099e/T0099e02.htm
[rd-fao3]: https://www.fao.org/4/t0099e/T0099e03.htm
[rd-gdm]: https://wsdot.wa.gov/publications/manuals/fulltext/M46-03/Chapter10.pdf
[rd-bdm]: https://wsdot.wa.gov/publications/manuals/fulltext/M23-50/Chapter12.pdf
[rd-fl]: https://highways.fhwa.dot.gov/federal-lands/pddm/dpg/earthwork-design
[rd-lib]: https://eng.libretexts.org/Bookshelves/Civil_Engineering/Fundamentals_of_Transportation/07%3A_Geometric_Design/7.03%3A_Earthwork
[rd-ewk]: https://www.mdt.mt.gov/other/webdata/external/esdc/library/Procedure-EWK.pdf
[rd-ug]: https://www.ugpti.org/dotsc/engcenter/downloads/2011-03_EarthworkAndMassDiagrams.pdf
[rd-la]: https://completestreetdesignmanual.engineering.lacity.gov/e-200-general-design-street-improvement-projects/e-240-calculations-and-problem-solutions/e-242-0
[rd-b1]: https://wsdot.wa.gov/sites/default/files/2025-06/Contracts-bidtabulation-25Y001.pdf
[rd-b2]: https://wsdot.wa.gov/sites/default/files/2026-02/Contracts-bidtabulation-26B001.pdf
[rd-b3]: https://wsdot.wa.gov/sites/default/files/2026-04/Contracts-bidtabulation-26Z001.pdf
[rd-b4]: https://wsdot.wa.gov/sites/default/files/2026-02/Contracts-bidtabulation-24C509.pdf
[rd-b5]: https://wsdot.wa.gov/sites/default/files/2025-06/Contracts-bidtabulation-24C514.pdf
[rd-mtp]: https://mdt.mt.gov/other/webdata/external/contractplans/contract/Archives/Average_prices/2025.pdf
[rd-neb]: https://dot.nebraska.gov/media/xqvdpg0p/aup-january-2025-december-2025.pdf
[rd-hci]: https://www.txdot.gov/content/dam/docs/division/cst/202608-hci-report.pdf
[rd-nct]: https://ncdot.gov/projects/corridor-k/Documents/a-0009c-feasibility-report.pdf
[lx-xsd]: https://raw.githubusercontent.com/mamift/LinqToXsdCore/master/GeneratedSchemaLibraries/LandXML/v1.2/LandXML-1.2.xsd
[lx-xsd2]: https://raw.githubusercontent.com/reacherwu/civil-mcp/main/schema/LandXML-1.2.xsd
[lx-origin]: https://raw.githubusercontent.com/mamift/LinqToXsdCore/master/GeneratedSchemaLibraries/LandXML/origin.md
[lx-linq]: https://github.com/mamift/LinqToXsdCore
[lx-jland]: https://www.mlit.go.jp/tec/content/J-LandXML_schema_v18.pdf
[lx-mcp-doc]: https://raw.githubusercontent.com/reacherwu/civil-mcp/main/docs/landxml.md
[lx-mcp-src]: https://raw.githubusercontent.com/reacherwu/civil-mcp/main/crates/civil-core/src/landxml.rs
[lx-essen]: https://raw.githubusercontent.com/KonstantinosChantzis/Civil3D-Terrain-Alignment-Profile/HEAD/data/ID49_Essen.xml
[lx-essen-lic]: https://raw.githubusercontent.com/KonstantinosChantzis/Civil3D-Terrain-Alignment-Profile/HEAD/LICENSE
[lx-mac]: https://raw.githubusercontent.com/mac999/landxml_parser/main/landxml_road_sample.xml
[lx-c3d-spi]: https://raw.githubusercontent.com/RustedGeom/rusted-geom/main/docs/landxml-test-files/C3DSpiralDoubleRadius.xml
[lx-c3d-des]: https://raw.githubusercontent.com/RustedGeom/rusted-geom/main/docs/landxml-test-files/C3DDesignExample.xml
[lx-ord-spi]: https://raw.githubusercontent.com/RustedGeom/rusted-geom/main/docs/landxml-test-files/OpenRoadSpiralDoubleRadius.xml
[lx-ord-ex2]: https://raw.githubusercontent.com/RustedGeom/rusted-geom/main/docs/landxml-test-files/OpenRoadExample2.xml
[lx-ord-tin]: https://raw.githubusercontent.com/RustedGeom/rusted-geom/main/docs/landxml-test-files/OpenRoadTin.xml
[lx-12d]: https://raw.githubusercontent.com/RustedGeom/rusted-geom/main/docs/landxml-test-files/12DExample.xml
[lx-rg-lic]: https://raw.githubusercontent.com/RustedGeom/rusted-geom/main/LICENSE
[lx-ord-ramps]: https://raw.githubusercontent.com/colewinstead/VeriCivil/main/tests/fixtures/840%20choice%20ramps.xml
[lx-vc-lic]: https://raw.githubusercontent.com/colewinstead/VeriCivil/main/LICENSE
[lx-im-m3]: https://raw.githubusercontent.com/buildingSMART-Finland/InfraModel/main/examples/M3_Road/0000_Alignments/M3_RS-CL.tg.xml
[lx-im-y10]: https://raw.githubusercontent.com/buildingSMART-Finland/InfraModel/main/examples/M3_Road/0000_Alignments/Y10_RS-CL.tg.xml
[lx-im-lic]: https://raw.githubusercontent.com/buildingSMART-Finland/InfraModel/main/LICENCE
[lx-ake-se]: https://raw.githubusercontent.com/EdmondAkello/LandXML-Road-and-Terrain-GIS-Tools/main/landxml/superelevation.py
[lx-c3d-sup]: https://help.autodesk.com/cloudhelp/2025/ENU/Civil3D-UserGuide/files/GUID-4D10ABA5-5EA0-41A8-BB61-C3F446CE7C6B.htm
[lx-c3d-imp]: https://help.autodesk.com/cloudhelp/2024/ENG/Civil3D-UserGuide/files/GUID-FB6846E6-9E14-4C2D-B06A-E96FBD1399DB.htm
[lx-c3d-exp]: https://help.autodesk.com/cloudhelp/2024/ENG/Civil3D-UserGuide/files/GUID-6B18C936-2397-4583-9EB5-481DB08C69CD.htm
[lx-c3d-unit]: https://help.autodesk.com/cloudhelp/2023/ENU/Civil3D-UserGuide/files/GUID-2592133C-49CA-4600-9B6D-7A830A8E5315.htm
[lx-c3d-about]: https://help.autodesk.com/cloudhelp/2023/ENU/Civil3D-UserGuide/files/GUID-C77216E8-09FA-4D63-8182-400E9C2DB0A4.htm
[lx-c3d-ifc22]: https://help.autodesk.com/cloudhelp/2022/ENU/Civil3D-IFC/files/GUID-F8433ACC-5D57-4CA2-B7A7-25A533559CEA.htm
[lx-c3d-ifc23]: https://help.autodesk.com/cloudhelp/2023/ENU/Civil3D-IFC/files/GUID-DE483576-24ED-4048-890C-A9A766A0536D.htm
[lx-c3d-ifcgap]: https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/IFC-4x3-export-of-an-alignment-doesn-t-work-in-Civil-3D.html
[lx-ord-imp]: https://docs.bentley.com/LiveContent/web/OpenRoads%20Designer-v2025.1/Help/en/topics/405971/GUID-27296ADB-2AD5-BFA9-8F68-ACA684F45255.html
[lx-ord-exp]: https://docs.bentley.com/LiveContent/web/OpenRail%20Designer%20Help-v15.1.1/en/exportgeometryord.html
[lx-ord-se]: https://docs.bentley.com/LiveContent/web/OpenRoads%20Designer-v2024.0.2/Help/en/topics/406410/GUID-5C45C2FB-5ECB-4F8C-BC22-B709C8BFFE6D.html
[lx-ord-ter]: https://docs.bentley.com/LiveContent/web/OpenRoads%20Designer-v2025/Help/en/topics/43823/GUID-2624E81F-9075-7299-FCDF-21830E8C0D85.html
[lx-ord-fix23]: https://docs.bentley.com/LiveContent/web/OpenRoads%20Designer-v2024.0.2/Help/en/topics/1916139/GUID-EE0397F4-9760-4F33-99A4-D4626982C8CB.html
[lx-odot]: https://www.oregon.gov/odot/EAST/Documents/GeometryExportImportUsingLandXML.pdf
[lx-tbc]: https://help.fieldsystems.trimble.com/tbc/1013.htm
[lx-quantm]: https://quantmhelp.trimble.com/utility-tools/Import-Alignments/Import-LandXML-alignments
[lx-f-scale]: https://forums.autodesk.com/t5/civil-3d-forum/import-xml-comes-in-at-wrong-coords-and-scaled/m-p/11720360
[lx-f-prec]: https://forums.autodesk.com/t5/civil-3d-forum/landxml-import-and-alignment-parameter-constraints/td-p/5352803
[lx-f-rot]: https://forums.autodesk.com/t5/civil-3d-forum/xml-export-missing-rot-for-curve-data/td-p/12671053
[lx-f-gap]: https://community.trimble.com/question/help-with-alignment-import-error
[lx-f-se]: https://communities.bentley.com/products/road___site_design/f/geopak-inroads-mx-openroads-forum/214034/how-to-import-superelevation-from-civil-3d-to-openroad-designer/650313
[lx-iso]: https://www.iso.org/standard/84123.html
[lx-ifc-al]: https://standards.buildingsmart.org/IFC/DEV/IFC4_3/HTML/lexical/IfcAlignment.html
[lx-ifc-h]: https://standards.buildingsmart.org/IFC/DEV/IFC4_3/HTML/lexical/IfcAlignmentHorizontalSegment.html
[lx-ifc-v]: https://standards.buildingsmart.org/IFC/DEV/IFC4_3/HTML/lexical/IfcAlignmentVerticalSegment.html
[lx-ifc-enum]: https://standards.buildingsmart.org/IFC/DEV/IFC4_3/HTML/lexical/IfcAlignmentHorizontalSegmentTypeEnum.html
[lx-ios]: https://github.com/IfcOpenShell/IfcOpenShell/tree/v0.8.0/src/ifcopenshell-python/ifcopenshell/api/alignment
[lx-ios-lic]: https://raw.githubusercontent.com/IfcOpenShell/IfcOpenShell/v0.8.0/COPYING.LESSER
