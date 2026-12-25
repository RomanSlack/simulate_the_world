# Farmington Canyon Complex: the gneiss north of Salt Lake City and of Antelope Island

Lane `rock-farmington`, 2026-12-25. Code: `layers/geology/src/forms/farmington.rs`.

Status of a value: **M** measured (the source gives it, or I counted it in the source's map data), **D** derived (sum shown),
**E** estimate (my judgement).

## Sources, all opened

| Key | Source |
|---|---|
| PP1476 | Bryant 1988, *Geology of the Farmington Canyon Complex, Wasatch Mountains, Utah*, [USGS PP 1476](https://pubs.usgs.gov/pp/1476/report.pdf), text read in the parts used |
| MP00 | Yonkee, Willis and Doelling 2000, in *The Geology of Antelope Island*, [UGS MP 00-1](https://ugspub.nr.utah.gov/publications/misc_pubs/MP-00-1.pdf), text read in the parts used |
| BP | UGS M-298DM, Bountiful Peak quadrangle, polygons, descriptions and structure symbols of the [UGS map service](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer), layers 3366 and 3369 |
| AI | UGS M-127DR, Antelope Island, same service, layers 2522 and 2519; the south quadrangle M-280DM, layers 2515 and 2513 |
| ALTA | `docs/research/rocks/alta.md` (branch `swarm/rock-alta`): ECOSTRESS means computed there, reused, not recomputed |
| OPT | `docs/research/measured-optics.md` |

Not opened: the M-298 and M-282 map sheets (PDF too large for the reader), Bell 1951, Andreasen 2007 (USU thesis), Doelling 1990 itself
(its unit texts are read through the map service).

**Trap for others:** the `Shape_Area` field of the map service is in web Mercator. True areas are 0.57 of it here
(checked on Antelope Island amphibolite: 0.299 km2 from the UTM outline against 0.525). Shares do not change, areas do.

## 1. Where it is, and what the engine has there

| Quantity | Value | Status |
|---|---|---|
| Complex in the Bountiful Peak quadrangle | 61.5 km2: gneiss and schist 0.798, sheared 0.106, quartzite with gneiss 0.082, pegmatite 0.010, amphibolite 0.004 | M BP (area D, 107.8 x 0.571) |
| Complex in the Antelope Island quadrangle | 22.0 km2: sheared, green 0.271; mixed gneiss 0.263; migmatitic granitic gneiss 0.205; red granitic gneiss 0.123; amphibolite with gneiss and granite 0.052; pegmatitic granite 0.041; layered gneiss 0.028; amphibolite 0.014; silicified 0.003 | M AI (area D, 38.7 x 0.569) |
| Class 7 cells of rock field v20, Wasatch (40.836 to 40.958 N) | 60,199 cells, mean rock share 0.005; 678 cells over 0.1; 6 over 0.5 | M field |
| The same, Antelope Island (40.849 to 40.869 N) | 2,119 cells, rock share 0 in every one | M field |

## 2. Rocks

| Quantity | Value | Unit | Status, source |
|---|---|---|---|
| Wasatch, gneiss and schist unit | thinly layered biotite-feldspar-quartz gneiss and biotite schist, quartzite layers common, pegmatite everywhere, amphibolite pods | - | M PP1476 |
| Layer thickness | 0.05 to 2, continuous over 10 to 100 | m | M MP00 |
| Thinnest | schist 0.005 between gneiss 0.05 | m | M PP1476, not built |
| Layers of the layered gneiss unit | usually 0.6 to 1.8, traced 90 or more | m | M AI |
| Migmatite layers | 0.005 to 0.075, lens-shaped to plane, grade into each other | m | M AI |
| White stringers along the foliation | 0.01 to 0.10 thick; length not found, 1 to 3 used | m | M PP1476, MP00; length E |
| Biotite schist lenses | up to 2 wide; not resistant, brown slopes and low ledges | m | M MP00 |
| Quartzite layers, Wasatch | lenses 1 to 2 thick and 10 to 20 long; thickest seen about 6 | m | M PP1476 |
| Quartz-rich gneiss, island | 1 to 30 wide; sharp jagged ridges, strongly jointed, stained red in places | m | M MP00, AI |
| Amphibolite | typically 1 to 3 thick and a few long; island 0.1 to 3, a few to 30 | m | M PP1476, MP00 |
| Amphibolite against the gneiss | less resistant: swales and saddles | - | M AI |
| Pegmatite, Wasatch | stringers of a few cm, many dikes 1 to 3, lenses 10 to 20 thick and a few hundred long | m | M PP1476 |
| Pegmatite, island | dikes and pods 0.01 to 1 wide, plus large bodies | m | M MP00 |
| Pegmatite against the gneiss | lighter and more resistant: cliffs, ridges, knobs | - | M BP, MP00 |
| Pegmatite crystals | up to 0.13 to 0.18 | m | M BP, AI |
| Grain of the gneiss | 1 to 2 | mm | M PP1476 |
| Sheared and altered (chlorite) share | about 0.20 of the whole complex | - | M PP1476 |
| Shear zones | 1 to a few tens thick from Weber Canyon north, 1,000 and more south of it; island 1 to 1,600 | m | M PP1476, MP00 |
| Quartz veins in the sheared rock | under 0.01 to over 3 wide | m | M MP00, not built |
| Share of each layer rock in the layered gneiss; share of stringers | in the code | - | E (sources give order and words only) |

## 3. Attitudes, counted from the UGS structure symbols

| Quantity | Wasatch (BP, 314) | Antelope Island (356) | Status |
|---|---|---|---|
| Dip p10 / p25 / median / p75 / p90, plain foliation | 15 / 25 / 35 / 50 / 65 | 38 / 50 / 67 / 80 / 87 | M |
| The same, sheared rock | 10 / 20 / 30 / 45 / 60 (81 of them) | not separate | M |
| Main dip direction | southwest to west (99 of 233 plain readings in 210 to 270) | east to southeast (156 of 356 in 90 to 150), fewer west-northwest | M |
| Angle between two readings under 250 m apart, median | 29 (106 pairs) | 29 (173 pairs) | M |
| 250 to 500; 500 to 1,000; 2,000 to 4,000 m | 29; 38; 40 | 32; 36; 49 | M |
| Fold axis | plunges 25 toward N 70 W | strike of the main foliation, north to northeast | M PP1476; MP00 |

**One attitude for the whole range, as other formations have, would be wrong here:** the foliation turns by about 30 degrees within 250 m.
The code draws panels of about 260 m, each with one of 32 measured (dip direction, dip) pairs. Panel borders are sharp, real ones are often folds (E).

## 4. Mapped bodies (length and width of the same-area ellipse)

| Body | Number per km2 | Median length, width | Largest | Share | Status |
|---|---|---|---|---|---|
| Pegmatite, Wasatch | 8 in 61.5 = 0.13 | 397, 91 m | 1,510 x 258 m | 0.010 | M BP |
| Amphibolite, Wasatch | 5 = 0.08 | 293, 92 m | 757 x 265 m | 0.004 | M BP |
| Sheared, Wasatch | 31 = 0.50 | 324, 112 m | 3,124 x 602 m | 0.106 | M BP |
| Pegmatite, island | 38 in 22.0 = 1.72 | 171, 49 m | 1,030 x 76 m; 689 x 390 m | 0.041 | M AI |
| Amphibolite, island | 42 = 1.91 | 117, 35 m | 739 x 91 m | 0.014 | M AI |
| Sheared, island | 81 = 3.68 | 172, 53 m | 3,557 x 663 m | 0.271 (0.279 as ellipses) | M AI |
| Unmapped pegmatite dikes and amphibolite pods | "ubiquitous"; 2 and 1 per 64 m cell used | widths above | - | - | count E |

A cover of rubble or brush hides bodies from the map, so numbers are lower bounds.

## 5. Joints, blocks, colours

| Quantity | Value | Status |
|---|---|---|
| Joints, island granitic gneiss | "widely spaced, well-developed", "angular, blocky", "large blocks, forming jagged cliffs and ridges" | M AI (words) |
| Joint spacing, joint attitudes, block size, roughness, lichen | not found; the rows hold judgement | E |
| Wasatch gneiss and schist, whole unit | grayish yellow to moderate brown, dusky to pale green, light olive gray to dark gray | M BP (words) |
| Layered gneiss, island | gray to brown to pink | M MP00 (words) |
| Migmatitic granitic gneiss | yellowish gray, light gray or pink; "uniform orangish-gray" as an outcrop | M AI (words) |
| Red granitic gneiss (Red Rocks, west side) | red to light brown | M AI (words) |
| Sheared rock | dark green; dark red where hematite; Wasatch greenish gray to medium bluish gray | M AI, PP1476 (words) |
| Pegmatite | white, yellowish gray, pale yellowish orange, light pink | M BP (words) |
| Amphibolite | black, greenish black to dark gray | M BP (words) |

| Linear Rec.709 | Fresh | From | Weathered (E, tinted as the words say) |
|---|---|---|---|
| light gneiss | 0.309 0.269 0.229 | M ALTA, mean of 5 gneisses | 0.290 0.245 0.195 |
| biotite gneiss | not found | - | 0.150 0.128 0.100 |
| schist | 0.158 0.141 0.116 | M ALTA, mean of 2 | 0.158 0.135 0.106 |
| quartzite | 0.377 0.330 0.281 | M OPT `rock_quartzite_grey` | 0.360 0.320 0.260 |
| amphibolite | 0.076 0.077 0.070 | M ALTA, mean of 3 | 0.095 0.080 0.062 |
| pegmatite | 0.541 0.494 0.392 | M ALTA, an aplite and 3 white rhyolites as stand-in | 0.480 0.420 0.330 |
| sheared, green | not found | - | 0.165 0.175 0.145 |
| red granitic gneiss | not found | - | 0.300 0.195 0.140 |

None of the samples is from Utah.

## 6. What the engine draws today (read, not rendered)

1. **No rock at all.** Class 7 has no end member in field v20, so `rock_unmix` returns nothing (found by `rock-alta`). `col-rocks` has a switch,
   `STW_ROCK_COLOURS=1`, that gives class 7 one colour; it is off by default.
2. **On Antelope Island a colour alone changes nothing:** the field's rock share is 0 in all 2,119 cells, so no rock would show. The rock share
   must be measured there first. In the Wasatch only 678 cells hold more than a tenth rock: this range is brush with ribs, not a wall.
3. The class-7 cells end at 40.958 N. The mapped complex goes on beyond the field's edge (40.994 N) to Ogden.

First look at 500 m: brown and gray-green brushy slopes with broken ribs, no long parallel ledges, pale knobs of pegmatite standing out. On the
island darker green ridges and, on the west side, red blocky cliffs. At 5 m: dark and light layers from a hand to a man high, bent, with white
stringers a finger wide.

## Tests

Eleven tests, plain `rustc` on stw-pod7 (1.92), up to 2,000 seeds, all pass:

| What | Form | Table |
|---|---|---|
| Dip p10 to p90, Wasatch | 15 / 25 / 35 / 50 / 65 | 15 / 25 / 35 / 50 / 65 |
| Dip p10 to p90, island | 40 / 48 / 65 / 80 / 85 | 38 / 50 / 67 / 80 / 87 |
| Median turn within 250 m; within 4 km, Wasatch | 25; 40 | 29; 40 |
| The same, island | 32; 52 | 29; 49 |
| Sheared, pegmatite, amphibolite share, Wasatch | 0.107, 0.0104, 0.0036 | 0.106, 0.0102, 0.0037 |
| The same, island | 0.281, 0.0418, 0.0136 | 0.279, 0.0414, 0.0136 |
| Colour near against far | within 0.3 % | 3 % allowed |
| Layer thickness by area p10 / median / p90 | 0.15 / 0.77 / 1.70 m | range 0.05 to 2 |

Two first guesses failed and were changed: panels of 160 m turned too fast (36 degrees within 250 m), and the row's layer thickness did not
match the form. Six wrong values put in on purpose were all caught. The angle targets are compared with random points; the map's
readings are clustered where rock is exposed. Not built into the app, not rendered.

## Wiring (for `col-rocks`)

- `forms/farmington.rs`: replace the first two lines by `use crate::formation::*;`, add `pub mod farmington;` to `forms/mod.rs`.
- `formation_table.rs`, class 7 beside `little-willow` (code 1): `WASATCH` 2, `ANTELOPE` 3, `RED_ROCKS` 4, `SHEARED` 5; `build_formation.py`
  the same codes. UGS symbols: `Xfcgs Xfcq Xfcp Xfca` to 2, `Xfcmr` and `XWfg KXa` to 5, `XWfr` to 4, other `XWf*` and `Xfc*` of the island to 3.
  Without a 1:24,000 polygon: 2 east of 112.0 W, 3 west of it.
- Class colour: `class_colours` gives class 7 the Little Willow row. By cells the class is 94 % Wasatch gneiss, so its mean should be
  `farmington::WASATCH.mean_rgb()`, about a fifth brighter, with Little Willow as the formation that differs.
- Do not put a ledge pattern with one dip on these cells: use `foliation(p, place, seed)`, then `layer_at` and `in_stringer`.
  `rock_at` is the reference for all of it together and too slow per pixel: put `big_bodies` in a storage buffer with a coarse grid.
- **Where the 1:24,000 map gives the sheared rock (code 5), leave out `big_bodies` of `Rock::Sheared`**, otherwise it is counted twice.
- Far view: `far_rgb(place)`; it holds clean rock without lichen and stain, `mean_rgb()` of the rows holds those but no bodies.
- Antelope Island needs a measured rock share first (section 6.2).
