# What a place knows: field values at known landforms

`layers/terrain/src/landforms/fields.rs` fills `Site` (ADR 0351, proposed). This is what it answers at 30 places in
the 1 m lidar tiles whose landform was read off a hillshade (700 m window, point in the middle) before the fields
were looked at. Pages: terrain v4 level 19; geology rock v21q level 18; ground map of Utah (`tools/ground_map.py`).
Ran on pod 5, 2026-12-25.

| place | E, N km (UTM 12) | elev m | slope | curv along 1/m | curv across 1/m | area m2 | above channel m | cliff above m | ground | rock |
|---|---|---|---|---|---|---|---|---|---|---|
| debris-flow cone, middle, channels beside it | 440.53, 4491.52 | 2203.8 | 0.224 | 0.00047 | 0.00102 | 136524 | 1.4 | 190.6 | Till | 0.000 |
| talus cone below a chute | 442.52, 4492.30 | 2450.8 | 0.411 | 0.00195 | -0.00091 | 75749 | 15.6 | 293.6 | Colluvium | 0.001 |
| cone, right flank | 443.20, 4492.28 | 2433.1 | 0.222 | 0.00012 | -0.00146 | 50293 | 22.1 | 239.3 | Till | 0.000 |
| talus apron below a rock wall | 438.20, 4491.71 | 2033.4 | 0.736 | 0.00114 | 0.00134 | 4768 | 85.2 | 282.7 | Colluvium | 0.001 |
| scoured cirque floor beside a lake | 440.93, 4494.82 | 2674.8 | 0.082 | 0.00332 | 0.00070 | 27879 | 1.0 | 164.2 | Colluvium | 0.000 |
| cirque floor, hummocky debris | 442.13, 4495.01 | 2846.4 | 0.286 | 0.00560 | 0.00611 | 8042 | 33.2 | 192.9 | Colluvium | 0.000 |
| talus sheet at the foot of pinnacles, cirque | 438.30, 4494.10 | 2971.7 | 0.677 | 0.00619 | -0.00281 | 8989 | 89.9 | 380.1 | Till | 0.085 |
| ridge wall above a cirque | 442.50, 4495.14 | 3004.6 | 0.984 | 0.00047 | 0.00504 | 978 | 302.7 | 74.5 | Quartzite | 0.757 |
| floor of a glacial trough, small creek | 441.45, 4497.55 | 2292.8 | 0.098 | 0.00078 | 0.00259 | 184312 | 0.2 | 291.7 | Alluvium | 0.000 |
| toe of a slope at the floor of Little Cottonwood | 441.41, 4491.72 | 2269.9 | 0.207 | 0.00106 | 0.00015 | 31274 | 16.7 | 205.4 | Till | 0.000 |
| broken quartzite face | 436.35, 4497.90 | 2098.9 | 0.908 | -0.00554 | 0.01695 | 3003 | 89.3 | 275.3 | Quartzite | 0.300 |
| chute between ribs, granite and quartzite wall | 438.92, 4493.45 | 3051.4 | 1.095 | -0.00725 | 0.00505 | 5944 | 116.2 | 357.7 | Quartzite | 0.773 |
| bedded ledges | 434.35, 4501.10 | 2511.6 | 1.046 | 0.00263 | -0.00007 | 1717 | 157.5 | 180.4 | Quartzite | 0.622 |
| bedded ledges | 435.56, 4500.66 | 2548.2 | 0.686 | -0.00019 | 0.01473 | 4295 | 205.1 | 209.2 | Quartzite | 0.550 |
| flank between gullies | 435.55, 4504.25 | 1928.2 | 0.822 | -0.00005 | 0.01513 | 2590 | 189.6 | 242.7 | Colluvium | 0.081 |
| gully line, soil and rock | 436.13, 4496.80 | 1773.0 | 0.389 | 0.00031 | 0.02185 | 193499 | 0.8 | 315.5 | Till | 0.013 |
| small gully in a side valley | 437.44, 4490.50 | 2383.9 | 0.463 | 0.00060 | 0.01000 | 91558 | 7.7 | 293.6 | Colluvium | 0.020 |
| smooth soil slope | 433.40, 4506.69 | 1690.8 | 0.551 | -0.00074 | -0.00095 | 1055 | 74.4 | 0.6 | Colluvium | 0.000 |
| soil slope, faint swales | 434.60, 4506.90 | 1960.6 | 0.572 | -0.00120 | 0.00272 | 4827 | 136.6 | 205.8 | Colluvium | 0.000 |
| smooth soil slope, high | 448.50, 4499.45 | 2665.2 | 0.546 | -0.00066 | 0.00144 | 5709 | 151.5 | 8.4 | Colluvium | 0.000 |
| terrace tread, Lake Bonneville (built over) | 432.65, 4495.60 | 1545.0 | 0.054 | -0.00107 | 0.00015 | 3340 | 20.4 | 0.0 | Alluvium | 0.000 |
| foot of the riser above it | 433.07, 4495.69 | 1556.3 | 0.315 | 0.00921 | -0.00064 | 42403 | 6.3 | 1.1 | Colluvium | 0.000 |
| floodplain inside a bend of the Jordan | 421.95, 4505.60 | 1291.0 | 0.002 | -0.00018 | -0.00017 | 341 | 0.5 | 0.0 | Alluvium | 0.000 |
| bank of the Jordan | 423.18, 4502.70 | 1297.2 | 0.017 | -0.00084 | -0.00035 | 471 | 4.2 | 0.0 | Alluvium | 0.000 |
| plain of the old lake bed | 425.40, 4505.85 | 1298.3 | 0.008 | 0.00025 | 0.00023 | 2070 | 0.8 | 0.0 | Alluvium | 0.000 |
| behind an end moraine | 433.19, 4490.76 | 1751.8 | 0.244 | 0.00249 | 0.00242 | 8059 | 13.3 | 114.9 | Till | 0.000 |
| outer side of a moraine | 432.55, 4491.10 | 1640.0 | 0.396 | 0.00494 | 0.00227 | 2965 | 39.8 | 0.5 | Till | 0.000 |
| creek in a gorge, road beside it | 436.534, 4497.045 | 1706.9 | 0.366 | 0.00685 | 0.00298 | 4076 | 12.2 | 300.8 | Colluvium | 0.008 |
| ridge crest | 435.65, 4494.73 | 2610.2 | 0.704 | -0.00367 | -0.00595 | 668 | 399.0 | 111.0 | Quartzite | 0.222 |
| foot of a debris cone | 440.45, 4491.40 | 2175.1 | 0.167 | 0.00079 | 0.00243 | 164906 | 0.9 | 130.6 | Till | 0.000 |

Slope is rise over run at about level-18 support (35 m). Against a plane fitted to the lidar in 34 m windows (27 of the
places) it is off by 0.022 at the median and 0.11 at most, elevation by 0.5 and 2.1 m.

## What this says about thresholds
- `rock` is 0.00 to 0.02 on every soil, talus, cone and fan place, 0.22 to 0.77 on faces, ledges and crests, 0.08 on broken flanks. A step between 0.05 and 0.2 divides them.
- `area` counts one cell's own water: 300 to 3,500 m2 on crests, plains and terraces, 1e3 to 9e3 on open slopes, 5e4 to 2e5 in gullies and on cones below a chute. It is a line one to three 17 m cells wide: 10 m beside a creek it is small again (creek: 4e3). Test `area` for a channel, `above_channel` for being near one.
- `above_channel`: channels begin between 3e4 and 3e5 m2. Under 2 m in the channel, 10 to 30 m at a slope's toe or on a cone, 75 to 400 m on slopes and crests.
- `cliff_above` is not a yes or no: 130 to 360 m in every steep canyon, also at gullies and ledges themselves. Combine it with slope and rock (talus: over 100 m, rock under 0.1, slope 0.35 to 0.8). It is 0 to 8 m on the soil slopes away from cliffs, and 206 m on one that has cliffs above.
- Curvature: open slopes are within 0.003 of zero, gully lines have 0.010 to 0.022 across the fall, crests -0.007 across. The mean over 35 m hides anything narrower.
- `ground` says what lies at the surface: the mapped rock only where a tenth of the cell or more is bare. Talus, soil and gully floors on quartzite answer Colluvium, not Quartzite. Cones and some gully floors in Little and Big Cottonwood answer Till: the map draws the glacial drift that wide. Cones and some gully floors in Little and Big Cottonwood answer Till: the map draws the glacial drift that wide. Cones and some gully floors in Little and Big Cottonwood answer Till: the map draws the glacial drift that wide.

## Where the landforms act there is only 30 m data
Generated relief goes outside the lidar, where level 19 is Copernicus GLO-30 resampled. The same 30 places from GLO-30
(cubic spline, as `build_pages.py`): slope differs by 0.036 at the median, elevation by +2.3 m (it sees the trees),
curvature across the fall at gullies is 0.004 to 0.014 instead of 0.010 to 0.022. Over three 4 km windows the mean weight
of every lane moves by at most 0.03 (21 lanes). So thresholds found on lidar hold outside it, on average.

Rock outside the geology box is estimated from slope and mapped unit, fitted to the rock field in the same three windows
on GLO-30 slopes. Mean bare share on mapped rock: 0.05 to 0.24 at slope 0.6 to 0.7, 0.14 to 0.34 at 0.7 to 0.8, 0.33 to
0.47 at 0.8 to 0.9, 0.47 to 0.57 at 0.9 to 1.0, about 0.65 above 1.1. On loose units 0.02 to 0.04 at 0.6 to 0.7 and 0.04
to 0.15 at 0.9 to 1.0. Limestone and shale show less rock than quartzite and granite at the same slope: not modelled.

## Do the weights of all lanes add up?
The lanes' own weights (20 or 21 lanes, as they stood between 00:55 and 01:04) on every level-19 cell of windows about 4 km
wide. Counted are landforms with a weight over 0.3. Right: with `shares.rs`, which lets the more specific landform go first.

| window | own weights: median sum | none | one to three | five or more | shares: median sum | none | one to three | four | five or more |
|---|---|---|---|---|---|---|---|---|---|
| lcc-cirques | 4.08 | 0.1 % | 22 % | 52.9 % | 1.93 | 0.1 % | 99 % | 0.6 % | 0.0 % |
| olympus | 3.31 | 0.8 % | 38 % | 27.8 % | 1.84 | 0.9 % | 99 % | 0.3 % | 0.0 % |
| front-foothills | 2.77 | 0.7 % | 54 % | 14.3 % | 1.45 | 1.0 % | 99 % | 0.2 % | 0.0 % |
| valley-jordan | 1.92 | 0.0 % | 89 % | 1.3 % | 1.00 | 0.2 % | 100 % | 0.0 % | 0.0 % |
| timpanogos | 2.55 | 1.2 % | 61 % | 16.9 % | 1.54 | 1.2 % | 98 % | 0.3 % | 0.0 % |
| oquirrh | 2.26 | 0.7 % | 82 % | 4.2 % | 1.87 | 0.8 % | 99 % | 0.4 % | 0.0 % |
| uinta-high | 4.10 | 0.0 % | 17 % | 51.7 % | 1.70 | 0.0 % | 100 % | 0.2 % | 0.0 % |
| westdesert | 1.70 | 0.0 % | 88 % | 0.6 % | 1.00 | 0.4 % | 100 % | 0.0 % | 0.0 % |
| wasatch-back | 1.87 | 0.0 % | 98 % | 0.0 % | 1.00 | 0.0 % | 100 % | 0.0 % | 0.0 % |
| stansbury | not run | not run | not run | not run | 1.85 | 0.6 % | 98 % | 1.0 % | 0.0 % |
| nebo | not run | not run | not run | not run | 1.85 | 0.8 % | 99 % | 0.3 % | 0.0 % |
| willard | not run | not run | not run | not run | 1.79 | 0.8 % | 99 % | 0.4 % | 0.0 % |

Divided by their sum, landforms in the mountains would each keep about a quarter of their height. With shares the sum never
passes 2: one thing the ground is made into, one cut into it.
Still wrong at 01:04, reported to the lanes: crests claim 0.3 to 0.4 of all mountain ground; landslides change by up to 0.9
within 25 cm; cirques, taluscones and gullies also claim ledges, creek gorges and smooth soil slopes.

## Specification: the channel line and the wide fall
Asked for by five lanes and two reviews, not wired: `Site` stays as it is until form-sum has handed over. A prototype with tests is `landforms/lines.rs`.

### 1. The nearest channel line
**What a place gets** (three new fields of `Site`, filled by `Fields::site`):

| field | meaning |
|---|---|
| `to_line: [f32; 2]` | metres east, north from the place to the nearest line; length 30 where there is none within 30 m |
| `line_down: [f32; 2]` | unit vector down that line; the fall of the place where there is none |
| `line_area: f32` | contributing area of the line there, m2; 0 where there is none |

**How.** On level-19 cells (17 m), once per drainage tile, from the same filled surface as `area`: each cell drains to its steepest lower
neighbour (D8). A cell with 3e4 m2 or more is a point of a line, joined to the point downstream. Five rounds of 1-2-1 along the line take out the
45 degree corners of the grid. A place looks at the pieces around it and takes the closest. Multiple flow stays right for `area`; it has no lines.

**Tiles.** Same planet-fixed tiles of 512 cells. Lines need a margin of 128 cells, not 512, so they come with the drainage at no extra reading.
They are not blended between tiles (two lines cannot be averaged): they must be the same, and they are, see below.

**Pages** read the tile, so a page edge is no border at all. **Cube faces:** a tile works in the cells of one face and the heights stop there.
Within 128 cells (2.2 km) of a face edge lines are not trustworthy and `Site::face_fade` alone, which is narrower, does not hide it. Utah lies on face 4;
anywhere else the source must first read heights across the edge.

**Across levels** a channel keeps its place because lines exist on level 19 only. Levels 20 to 23 ask the same pieces with finer addresses. Coarser levels
show the hollow the line came from. The smoothed line may leave the lowest cell by several metres (9 m allowed in the test), so a generator must blend its
floor into the hollow, not assume the line is the lowest point.

**Cost.** 120 to 650 ms of one core for a tile with margin 128 on the loaded pod (indicative), of about 1.3 s for the tile. One tile covers 64 level-19 pages:
2 to 10 ms a page. In the prototype a place scans about 100 cells, too slow for 65,000 places a page: list the pieces of each 64 m block first.

**Measured** (terrain v4, nine windows across Utah, one 9 km tile border each, places every 0.5 m, 3,000 to 6,000 of them within 30 m of a line):

| margin, cells | seen from one side only | off by over 0.25 m | windows with any fault |
|---|---|---|---|
| 8 | 35 to 67 % | 5 to 29 % | 9 of 9 |
| 32 | 0 to 3.8 % | 0 to 3.8 % | 5 of 9 |
| 64 | 0 to 3.7 % | 0 to 2.9 % | 2 of 9 |
| 128 | 0 | 0 | 0 of 9 |

No line ends inside a tile. From its head a line runs 300 to 410 m (median) to a junction with one carrying three times as much; the washes' own lines broke after 100 to 200 m.
**From 30 m data against lidar:** of the lidar's channel cells over 1.2e5 m2, a line made from GLO-30 lies within 20 m for 0.86 (cirques), 0.76 (Olympus) and
0.60 (foothills); within 10 m for 0.52, 0.45 and 0.30. The lines are the drainage of the ground we draw, not a survey of the real one.

**The test that fails if a line jumps at a border:** `lines_do_not_jump_at_a_border` (two tiles, 4,000 places on their border, same line to 1 cm) and
`a_line_never_breaks_off`. On real pages the same comparison fails at margin 64 and passes at 128, so it can fail. Keep both and run them on `Tiles` once wired.

**Open.**
- Halfway between two lines `to_line` flips. The distance is continuous, the vector is not: use the distance and `line_area`, and let the cut end before half the spacing.
  At a junction take the deeper of the two nearest cuts, which needs the second nearest line too.
- Gullies begin at some 1,000s of m2 (check-looks), below the 3e4 m2 of a line. Lowering the start to 5e3 m2 is 19 cells: on an even slope D8 then draws parallel
  lines along the grid. Start there only where the ground is hollow across the fall (`curv[1]` over 0.005). Not tried.
- Where the river product has a creek, its line wins and these lines fade within 30 m of it.

**Who uses it.**

| lane | how |
|---|---|
| washes | the axis of the cross-section instead of its own cell lines; width and depth from `line_area` |
| gullies | one gully per line, widening down it and joining at a Y, instead of repeated lenses; steps across the floor along `line_down` |
| chutes | distance to the axis, so wide chutes can be cut; the runout follows the line |
| taluscones | the apex is where a line leaves rock for loose ground; cones spread from there |
| fans | trunk channel from the apex; faded by the same `line_area` as washes, so it is not drawn twice |

### 2. The fall at a chosen width
Three lanes measured on lidar that their pattern follows a wider fall than the 32 m one: fans about 40 m; deltas a Gaussian of sigma 30 m, about 100 m across
(relief across over along 1.6 to 2.1, with the 32 m fall 1.3 to 1.5); cirques a 600 m Gaussian (grain 11 degrees from it, 33 from the 32 m fall).
So one function, not three fields: **`Fields::fall(i, j, sigma) -> [f32; 2]`**, uphill gradient (east, north) of the ground under a Gaussian of `sigma` metres.
Each generator that wants it names its sigma in the `Generator` table and gets the answer as an argument, as `raw_along(s, seed, wide)` of deltas already does.

**How.** A stack of height grids per drainage tile, each half as fine as the last, reduced by 1-3-3-1 / 8 both ways, and read with a quadratic B-spline, whose
gradient has no steps. Smoothing widths follow from the filters (computed, not measured), for cells of 16.5 m:

| level | 18 | 17 | 16 | 15 | 14 | 13 |
|---|---|---|---|---|---|---|
| sigma, m | 22 | 46 | 93 | 186 | 373 | 746 |

A sigma between two levels takes both gradients, mixed linearly in the variance (sigma squared), which gives exactly the variance asked for. 40 m lies between 18 and 17, 600 m between 14 and 13.

**Borders.** The grids are planet-fixed (512 is a multiple of 64), so every tile reduces the same cells. The widest needs about 3 sigma, 2.2 km or 136 cells, of the 512 the margin
has, so tiles agree without blending. Face edges as above, 2.2 km for the widest.
**Cost.** All levels together hold a third of the cells of level 19; far below the flood. Nine reads per level and place.
**Tests to write with it:** a plane keeps its gradient at every sigma; a sine of wavelength L is damped by exp(-2 (pi sigma / L)^2) within 5 %; two tiles give the same answer on their border to 1e-5;
a knoll 30 m wide turns the 40 m fall by less than a quarter of what it turns the plain one.
`lines.rs` has the simplest case, `broad` (one width, about 45 m, estimated), tested on a plane and a knoll.

## Tried
- Lake beds, till and alluvium told apart by height and slope from the one unconsolidated class of the rock field: the
  floodplain of the Jordan came out as lake bed, both moraines as colluvium. Replaced by the state map with its units kept apart: all four right.
- Floodplain 300 m to either side of every stream over 3 km2: a scoured cirque floor became alluvium. The width now grows with the root of the area.
- Drainage of one tile without its neighbours' view: areas step at the tile edge. Blended over 64 cells; the edge is no rougher than elsewhere (test, synthetic hills).

## Limits
- Areas are lower bounds beyond about 9 km of catchment length: a river is known as a river, not by its size.
- Estimates: channel start (3e4 to 3e5 m2), floodplain width, debris reach (400 to 600 m), volcanic and metamorphic rock answering Quartzite.
- The map is 1:500,000: borders are off by some hundred metres (mapped alluvium with slopes over 0.6 exists; it answers Colluvium).
- Utah only. Elsewhere: limestone where steep, alluvium where flat. A window must lie inside one cube face.
