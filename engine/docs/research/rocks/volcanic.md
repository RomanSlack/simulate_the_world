# Volcanic rocks: Keetley Volcanics (Park City to Heber) and the Traverse Mountains

Lane `rock-volcanic`, 2026-12-25. Code: `layers/geology/src/forms/volcanic.rs`.

**This rock is almost never a cliff.** Every map says the same: rounded hills, deep soil, poor exposure, and loose volcanic boulders lying
on the ground. The right picture is a grass and brush slope with grey boulders, not a rock wall.

Status of a value: **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (my judgement).

## Sources, all opened

| Key | Source |
|---|---|
| M296 | Biek 2022, [Park City East, UGS M-296DM](https://ugspub.nr.utah.gov/publications/maps/m-296/m-296.pdf), text, and its polygons, lineaments and dips on the [UGS map service](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer), layers 3312, 3313, 3315 |
| M295 | Biek 2022, Heber City, UGS M-295DM, unit polygons and text, layer 3295 |
| O763 | Kamas, UGS OFR-763, layer 3700, unit text |
| O770 | Francis, UGS OFR-770DM, layer 4382, unit text |
| M210 | Biek 2005, Lehi, UGS M-210, layer 1882, unit text |
| M208 | Biek 2005, Jordan Narrows, UGS M-208, layer 1898, unit text |
| SN | UGS Survey Notes, [Ancient volcanoes of the central Wasatch Range](https://geology.utah.gov/map-pub/survey-notes/wasatch-volcanoes/) and [The Traverse Mountains](https://geology.utah.gov/map-pub/survey-notes/the-traverse-mountains/), read through a summarising web tool |
| ECO | [ECOSTRESS spectral library](https://speclib.jpl.nasa.gov/), spectra turned into linear Rec.709 with `layers/materials/tools/spectra_to_rgb.py` |
| R20 | The engine's rock field v20 (`R18.pages`), cells of class 6 counted on the pod |

Tried and not read: Bromfield and Crittenden 1971 (GQ-852), Woodfill 1972.

## 1. Units and how much of each

Areas in the Park City East quadrangle (146.6 km2), summed from the polygons.

| Unit | Rock | Area km2 | Thickness m | Status |
|---|---|---|---|---|
| Silver Creek breccia `Tksc` | andesite to rhyodacite mudflow breccia (lahars), few lava flows and tuffs | 44.9 | to 300; 430+ south-east of Heber; Coyote Canyon breccia `Tkcc` to 460 | M M296, M295 |
| Tuff unit `Tkp` | white to light grey and yellowish grey fine tuff, tuffaceous mudstone and sandstone | 15.3 | to 180; 220+ in Center Creek | M M296 |
| Lava flows `Tkt`, `Tksh`, `Tkrf`, `Tkn` | medium grey to greyish red porphyry | 4.75, 3.67, 1.38, 0.98 = 10.8 | 300, not given here, 60, 90 | M M296 |

Shares of the 71.0 km2: breccia 0.63, tuff 0.22, lava 0.15 (D).

Traverse Mountains: east (`Tv`, Lehi) mostly block and ash-flow tuff, with breccia and few flows, much of it altered; west (`Tvy`, `Tvby`,
`Tvfy`, Jordan Narrows) the same rocks, 300 m and more thick, flows to 20 m (M M210, M208).

## 2. Form

| Quantity | Value | Unit | Status, source |
|---|---|---|---|
| Landform of the breccia | rounded hills, "typically with a deep regolith and poor exposure", "commonly covered with a lag of volcanic boulders" | words | M M296, M295, O763 |
| Boulders on the tuff unit | generally none; soils white, poorly drained | words | M M296, O763 |
| Largest common clasts, Keetley breccia | "commonly as much as" 1.5 to 3 (5 to 10 feet) | m | M O763, O770 |
| Largest clasts, Traverse tuffs | to 2 or more (6 feet) | m | M M210, M208 |
| Clast shape | subangular to subrounded (breccia, west Traverse); lag boulders subrounded | words | M M208, O763 |
| Clast range | pebbles to large boulders | words | M M208 |
| Matrix | carries the clasts ("typically matrix supported"), sand to pebble size, crystals of feldspar, biotite, hornblende | words | M M208 |
| Clast share of a clean face | not found; 0.35 used (matrix supported means under about half) | - | E |
| Median clast, median lag boulder, boulders per area | not found | - | E in the code |
| Lava flow thickness, Neel Hollow | 10 to 13 | m | M O763 |
| Lava sheet of Francis | 35 thick, "well-developed vertical cooling joints" south of the Provo River | m | M O770 |
| Column width | not found; 0.3 / 0.6 / 1.2 used | m | E |
| Crystals in the lavas | 20 to 30 % of the rock, 1 to 5 mm (35 to 63 % of the stones counted by Feher 1997, [MSU thesis](https://d.lib.msu.edu/etd/26630/FULL_TEXT/view), read through a summarising web tool) | - | M M296, M295 |
| Tuff bed without clasts, east Traverse | at least 8 thick | m | M M210 |
| Opalite (silicified rock, east Traverse) | brittle, "colorful", grades outward to clay-rich rock | words | M SN; mapped area 0.08 km2 of 9.9 M M210 (layer's own area units) |
| Foreign blocks in the breccia ("Silver Creek chaos": Nugget, Ankareh, Weber) | mostly several m to several tens of m; the largest nearly 1.6 km | m | M M296 |

## 3. Lineaments (probably joints)

Straight lines on the ground, mapped by Biek from air photos: "prominent lineaments, likely joints" (M296). The abstract of the Francis map ([GSA 2025, 409779 and 409706](https://gsa.confex.com/gsa/2025RM/webprogram/Paper409779.html)) says they
are covered with vegetation, so on a dry slope they are stripes of denser brush.

| Quantity | Value | Status |
|---|---|---|
| Lines in Keetley rocks, Park City East | 231, together 57.6 km | M |
| On the breccia | 171 lines, 41.1 km on 44.9 km2: 0.915 km per km2, 3.8 lines per km2 | M, D |
| Length p10 / median / p90 / max | 96 / 197 / 435 / 1304 m | M |
| Lines per 1024 m cell, 19 cells mostly on breccia | 17 8 6 4 4 2 2 1 1 1 1 and eight zeros | M |
| Strike | axial mean N 25 E by length (N 27 E by count), resultant 0.60 (0.52); long lines are straighter: 0.39 under 150 m, 0.55, 0.66 over 300 m; 127 of 231 between N 15 E and N 60 E | M |
| Bedding in the volcanic rocks | 33 dips: p10 6, median 17, p90 39 degrees, in all directions: the mean plane dips 3 degrees toward N 68 E | M M296 |
| Width of the stripe | not found; 1.5 to 6 m used | E |

## 4. Colours (linear Rec.709)

| Entry | Value | From |
|---|---|---|
| andesite breccia, Ouray (ward28) | 0.217 0.230 0.189 | M ECO |
| andesite porphyry with plagioclase and hornblende, Colorado (ward30) | 0.223 0.201 0.154 | M ECO |
| mica dacite porphyry, Colorado (ward27) | 0.175 0.180 0.166 | M ECO |
| andesite, dark, Saipan and Agrigan (h1, h4) | 0.069 0.067 0.063; 0.113 0.106 0.095 | M ECO |
| andesite, Saipan (h2) | 0.216 0.215 0.204 | M ECO |
| reddish rhyolite, Colorado (h1) | 0.166 0.107 0.093 | M ECO |

None of these samples is from the Wasatch. The words of the maps: breccia light grey, lavas medium grey to greyish red, tuff white to
yellowish grey, Traverse tuffs grey, brownish or pinkish grey. No measured spectrum of a tuff was found: its colour is E.

## 5. What the engine draws today (read and counted, not rendered)

1. **The Keetley Volcanics are outside the rock field.** Its box ends near 111.545 W; the Park City East map begins at 111.500 W. So
   this layer gives no rock there (stones from other layers were not checked). Giving class 6 a colour changes nothing at Keetley.
2. Inside the box 184,716 cells are `volcanic`, but only 566 have a rock share over 0.1 and 8 over 0.5. So the missing end member hides
   little; what is missing on all the others is the boulders on the soil. By place: west Traverse and Oquirrh 94,370 cells (299 over 0.1),
   40.83 to 40.98 N on the east edge 54,119 (0), 40.41 to 40.50 N 111.55 to 111.67 W 17,957 (7), east Traverse 10,345 (54).
3. The doubtful patches of `alta.md` are the same 1,150 cells here (427 + 400 + 323); 40 of them have a rock share over 0.1. `alta.md`
   looked at three of the four on 1:24,000 maps and found no lava (not checked again here): they should not get this rock.

What a visitor sees wrong at Keetley and on the Traverse Mountains: smooth soil where there should be grey, brownish red and dark boulders up
to a man's height, in groups, on rounded brushy hills, with straight denser stripes running north-north-east; white bare soil below them.

## 6. What the code gives

| Item | Value | Status |
|---|---|---|
| Boulders per 8 m cell | 0 in half the cells, 1 to 9 in the others, mean 1.5; none on the tuff | E; none on tuff M |
| Long axis, Keetley | median 0.53, p95 2.5, largest 2.76 m | upper end M, rest E |
| Long axis, Traverse | the same times 0.7, largest 1.93 m | upper end M, rest E |
| Ground under boulders | 1.3 % Keetley, 0.65 % Traverse | E (from the two above) |
| Kinds | 10 grey, 4 greyish red, 2 dark of 16 | E; colours of each M (ECO, not local) |
| Buried share, axis ratios | 0.25 to 0.60; middle 0.62 to 0.88 of the long one | E |
| Lines | count, length and strike as section 3 | M |
| Flows | 10 to 13 m; scoria 1 to 2 m thick on half of the 350 m runs | M; scoria thickness and share E |
| Rows `KEETLEY_BRECCIA`, `KEETLEY_TUFF`, `KEETLEY_LAVA`, `TRAVERSE_TUFF` | all colours but the lava's fresh and stained ones, shares, lichen, roughness, joint spacing | E |

## Tests

Seven tests, plain `rustc` on pod 7, 1,000 seeds, against `formation.rs` of `swarm/col-rocks`. They hold sizes, line density, length, strike,
grouping and flow thickness to the map values, and far cover and colour to the near ones within 3 %. Twenty wrong values were put in one by
one: 17 were caught at once, the other 3 after the tests were made tighter. The tests cannot say whether the boulder density is right, because
no source gives it: count some in the field or on 15 cm air photos. Not built into the app, not rendered.

## Wiring (for `col-rocks`)

- `forms/mod.rs`: `pub mod volcanic;`. In `volcanic.rs` replace the first two lines by `use crate::formation::*;`.
- `lib.rs`, class 6 end member, only where `index.json` has none: `TRAVERSE_TUFF.mean_rgb()`, not the dike colour `alta.md` proposes: the
  volcanic cells inside the box are not dikes.
- Formation rows: `TRAVERSE_TUFF` for the volcanic cells of the Traverse Mountains (`Tv`, `Tvy`, `Tvby`, `Tvfy`). No row for the four patches
  in the range (section 5.3): leave them to the rock around them. The two patches on the east edge were not checked against a 1:24,000 map.
- `boulder(cell, k, ground, seed)` belongs to the pass that draws loose stones, on soil of class 6, where slopes are too gentle for rock.
  Far away use `boulder_cover(ground)` and `STONES`. Frame: metres east, north, up from the rock anchor, 1/256 m integers.
- The Keetley rows and `lineament` need the rock field to reach 111.25 W (`build_rock.py --box`) and the units of layers 3312, 3295, 3700 and
  4382 in the formation map. `Lineament::cover` is for the plants (denser brush), not for the rock colour.
