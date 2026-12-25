# Glacial till, moraines and polished bedrock of the Wasatch (rock-till, 2026-12-25)

Form in code: `layers/geology/src/forms/till.rs`. Mapped polygons: `layers/geology/tools/till_units.py`.
**M** measured (the source gives it), **D** derived (the sum is shown), **E** estimate (our judgement). "Lidar" is our own measurement on USGS 3DEP 1 m ground: Bells Canyon on tile x43y450 (2023), Lake Blanche on x44y450 (2020).

## Where the ice was, and what lies there now

| quantity | value | | source |
|---|---|---|---|
| lowest moraine, Bells Canyon | outer 1,500 m (4,920 ft), inner 1,554 m (5,100 ft) | M | [1] |
| lowest moraine, Little Cottonwood | outer 1,536 m (5,040 ft), inner 1,548 m (5,080 ft) | M | [1] |
| later stands, Little Cottonwood | 2,012, 2,124, 2,207 and 2,365 m (6,600, 6,970, 7,240 and 7,760 ft) | M | [1] table 1 |
| depth of the Little Cottonwood ice | 137 to 259 m (450 to 850 ft), 19 km long | M | [2] |
| depth of the Big Cottonwood ice | 152 to 244 m (500 to 800 ft); it reached only about 8 km down, to Reynolds Flat | M | [2] |
| age, Bells Canyon outer and inner crest | 21.9 +- 2.0 and 16.8 +- 0.7 thousand years | M | [3] |
| mapped till, Draper and Sugar House quads | 1,253 ha: moraines 566, other till 658, old (Dry Creek) till 29 | M | [4], our sum |
| of it in **Neffs Canyon, beside Mount Olympus** | 84 ha, 40.651 to 40.674 N, 111.764 to 111.750 W (the quad ends there) | M | [4] |
| thickness | moraines up to 70 m, other till under 10 m, Neffs moraines under 30 m | M | [4] |
| till of Big Cottonwood Canyon, Lake Blanche, Broads Fork, Albion Basin | not found as polygons in this map service | | |

The big moraines at the canyon mouths are "Bull Lake" in [1], but the exposure ages in [3] put them in the last glaciation (Pinedale). We use Pinedale numbers for them.

(a) Map symbols: Qgmbc, Qgbc, Qgmdc, Qgdc, Qgmy, Qg, Qg/Tlc (Draper OFR-683DM), Qgmp, Qgp, Qg (Sugar House M-285DM). `build_rock.py` turns "glacial drift" of the state map into class 1, unconsolidated, the same class as alluvium and landslides, so after the build it cannot be told from them.
(b) Exposed: both sides of the mouths of Bells and Little Cottonwood canyons (1,500 to 1,850 m), Neffs Canyon, all north-facing cirques.
(c) Seen first at 500 m: a straight, even ridge with a crest 10 m wide and 32 degree sides, dotted with pale boulders. At 5 m: pale worn blocks half sunk in brown stony soil. The engine draws no boulder on till: `talus.rs` needs rock class 2 or higher, or a cliff above.

## Form of the ridges

| quantity | value | | source |
|---|---|---|---|
| relief of the inner Bells moraine | about 180 m (600 ft) | M | [1] |
| lateral crest above its foot, Bells | 42 to 70 m (medians of 4 flanks, 107 profiles) | M | lidar |
| steepest 20 m of the flank, Bells laterals | 30 to 34 degrees (medians), p10 to p90 20 to 36 | M | lidar |
| end moraine, Bells, north limb | 32 degrees on one side, 16 on the other, crest radius 42 m | M | lidar, 27 profiles |
| crest radius of curvature, laterals | 10 to 12 m (p10 to p90 9 to 14) | M | lidar |
| crest width 1 m below the top | 9 to 10 m (8 to 11) | M | lidar |
| mean flank, Pinedale against Bull Lake, Idaho | 25 against 15 degrees | M | [5] |
| small moraines up canyon | 12 to 30 m high (40 to 100 ft), steep, one to three crests | M | [1] |

The ridges are already in the terrain (1 m lidar), so the form adds only what lies on them.

## Boulders

| quantity | value | | source |
|---|---|---|---|
| boulders over 22.4 cm, Pinedale moraines | 36 and 30 per 25 m2, so 1.44 and 1.20 per m2 | M | [5], [6]: granite and quartzite moraines of the Albion Range, Idaho, 250 km north-west |
| the same, Bull Lake moraines | 9 and 20 per 25 m2, so 0.36 and 0.80 per m2 | M | [5], [6] |
| blocks standing over 0.7, 1.0 and 1.5 m, Bells | 2.8 to 4.8, 0.4 to 0.7 and 0.1 to 0.3 per hectare | M | lidar, a lower bound: the ground filter removes blocks |
| exposed height over exposed diameter | 0.5 to 1.0 m on 1.5 to 3.0 m; 0.4 to 2.0 m on 1.0 to 5.0 m: about 0.35 | M | [7], Colorado |
| size law | N(>d) = 1.3 (d / 0.224 m)^-3.6 per m2 | D | 0.7 m high is 1.9 m wide at that ratio. The lidar count alone gives an exponent of 3.8 to 4.1; lowered to 3.6 for the blocks the filter removes |
| nearest neighbour of a boulder over 22.4 cm | 0.44 m on average | D | 0.5 / sqrt(1.3), random placing |
| ground covered by boulders over 22.4 cm | 18% (old till 8%) | D | size law, times the mean outline 0.93 of its box, times long over middle axis 1.30 |
| the same for all stones over 14.4 cm | 36% (old till 16%) | E | the size law carried below what was counted. For comparison, a stony mountain soil of eastern Utah has 32% boulders, stones and cobbles on its surface [12] |
| long axis of boulders over 22.4 cm | 0.29, 0.35, 0.55 m (p10, median, p90) | D | size law |
| largest | 3 m (Bells, old ridge), over 6 m (Hogum Fork), up to 9 m long (Little Cottonwood wall) | M | [1] |
| shape | subangular to subround, "soled or faceted", some striated; "differentiates them from talus" | M | [1], [4] |
| the same up canyon (Hogum Fork, Maybird, young cirque moraines) | large angular blocks, little fine material between | M | [1] |
| roundness (corner radius over inscribed radius) | 0.17 to 0.49 | E | limits of the class names (Powers 1953), from memory, not opened |
| middle and short axis over the long one | 0.76, 0.57 | E | not found for these moraines |
| part of the short axis under ground | 0.25 to 0.50 | D | 1 - 0.35 / 0.57 = 0.39 in the middle |
| rock, Bells | all quartz monzonite, "the only rock type upstream" | M | [1] |
| rock, Little Cottonwood | mostly quartz monzonite; "many cobbles and smaller sized fragments are quartzite, limestone, dolomite, and tillite" | M | [1]; the shares in code are E |
| rock, Albion Basin | limestone, dolomite and quartzite, angular to subangular, sandy silt matrix | M | [1]; shares E |
| rock, Neffs Canyon and Lake Blanche | quartzite with some argillite (Neffs also limestone) | E | from the rocks upstream |
| erratics on bare rock | present, "scattered white-colored granitic" along upper Big Cottonwood, up to house size | M | [2]; number per area not found, 0.01 per m2 over 22.4 cm is E |

## Matrix, soil and plants

| quantity | value | | source |
|---|---|---|---|
| matrix | loose coarse arkosic sand (last glaciation); compact, silty and sandy (older) | M | [1] |
| matrix grains, granite till | sand 54 to 70, silt 26 to 39, clay 3 to 7% | M | [8] site FL-1, Wyoming |
| topsoil (A, 5 to 30 cm) | 10YR 4/1 to 4/2: 0.147 / 0.112 / 0.081 | M, colour D | [1]; mean of the two chips in `soil_series_rgb.csv` |
| under it (B, 60 to 75 cm) | 10YR 5/4: 0.291 / 0.176 / 0.072 | M, colour D | [1]; from chip 5/3, chroma scaled at equal luminance |
| fresh scar (C) | 10YR 6/2 to 2.5Y 7/4; 6/2 is 0.356 / 0.283 / 0.211 | M, colour D | [1]; from chip 6/3 in the same way |
| boulders, inner moraine | "whitish": 0.303 / 0.286 / 0.258 | M word, colour D | [1]; 90th percentile of `rock_granite` |
| boulders, outer and old | "brownish", stained or decayed over 13 mm deep, grus round them: 0.236 / 0.205 / 0.165 | M word, colour E | [1], [4] |
| plants | aspen, then spruce and fir on the later moraines ("thickly forested"); a mile-long aspen moraine at Brighton | M | [1], [2] |
| plants on the Bells and Little Cottonwood moraines | Gambel oak zone | E | altitude and [1] figure 3 |

## Polish and striations

| quantity | value | | source |
|---|---|---|---|
| direction | "parallel to the direction of ice movement" | M | [9] |
| ice direction at Lake Blanche | toward about 306 degrees: slope of a plane fitted over 450 m radius, 234 floor points, axis resultant 0.70 | D | lidar |
| lineation of the slab there, 2 to 12 m wide ridges | peak at 140 to 170 degrees, three times the share at 30 to 60 | M | lidar; bedding may add to it |
| **direction the engine uses** (slope over about 100 m) | axis resultant 0.18, near random; 48 to 54 degrees off in the median, two thirds of points more than 30 off | M | our port of `alpine.rs` |
| best averaging radius | 450 m (resultant 0.70; 100 m 0.06, 200 m 0.30, 300 m 0.63, 600 m 0.58) | M | lidar |
| width of a stria | 3.7 mm on average | M | [10], 50 striae on gneiss, Norway |
| length over width | always over 10 | M | [10] |
| large plucked striae | about 10 cm wide, 2 cm deep | M | [11] |
| spacing, depth and gloss of striae on Wasatch rock | not found; 12 mm, a tenth of the width, roughness 0.30 polished to 0.80 flaked | E | |
| polish left | "well preserved" on last-glaciation rock, "very few areas" on older | M word | [1]; quartzite 0.5 and monzonite 0.25 are E |
| who keeps it | quartzite; softer rocks "do not preserve striations and polished surfaces as well" | M | [9] |

## Wiring (for col-rocks)

1. `pub mod forms { pub mod till; }` in `lib.rs`. `till::FORMATION` is the row of the last-glaciation till, granite boulders.
2. `python3 layers/geology/tools/till_units.py OUT.geojsonl` gives 148 polygons (0.46 MB, one minute); burn `code` into the cells of `build_rock.py`. The codes are those of `Till::from_code`.
3. In `talus.rs`, `slot()`: where the till code is not 0, call `till::boulder(...)` with the same class, face and cell in place of the `APRON` and `TOE` roll. Its cells are the lattice of `FINE_LEVEL - k`. `settle()` then takes `sunk` for `bury`, and an archetype by `round`.
4. Archetypes: `block_shape::worn` draws exponents 2.3 to 3.9, a roundness of 0.80 to 0.41 (`till::roundness`). Till needs 0.17 to 0.49, exponents 3.4 to 8.6, with one flat sole.
5. Striations: `till::ice_axis` for the direction (notes to alpine and view-lake carry the two-line fix), `till::polish` for the fine relief.

## Sources, all opened tonight ([7], [10], [11] only the passages used)

[1] Richmond 1964, [USGS PP 454-D](https://pubs.usgs.gov/pp/0454d/report.pdf).
[2] Eldredge 2010, [Utah Geological Survey, GeoSights](https://geology.utah.gov/map-pub/survey-notes/geosights/glacial-landforms-in-big-and-little-cottonwood-canyons/).
[3] Laabs and Munroe, [Lake Bonneville conference 2018](https://par.nsf.gov/servlets/purl/10191138).
[4] Utah Geological Survey vector maps OFR-683DM and M-285DM, [map service](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer).
[5] Mitchell 2003, [Keck Geology](https://keckgeology.org/wp-content/uploads/2024/07/mitchell-2003.pdf). It gives the limit as "22.4 cm (10 in.)"; 10 in is 25.4 cm.
[6] Welty 2003, [Keck Geology](https://keckgeology.org/wp-content/uploads/2024/07/welty-2003.pdf).
[7] Briner 2009, [boulder and pebble ages, Colorado](https://nsmsites.caset.buffalo.edu/briner/buf/pubs/Briner_2009.pdf).
[8] Shroba 1989, [USGS OFR 89-370](https://pubs.usgs.gov/of/1989/0370/report.pdf).
[9] McCalla, [Utah Geological Survey, Glad You Asked](https://geology.utah.gov/map-pub/survey-notes/glad-you-asked/glacial-striations-vs-slickensides/).
[10] ["Striations" at Mjolkedalsbreen, J. Glaciology](https://resolve.cambridge.org/core/product/E31D7AA357F3D33BAE2CE60AD1F74FBF/core-reader).
[11] [Crescentic fractures and gouges, J. Glaciology](https://www.cambridge.org/core/product/AA00B917E4A8D3A9E87F40B230BED72D/core-reader).
[12] NRCS, [Longabaugh series](https://soilseries.sc.egov.usda.gov/OSD_Docs/L/LONGABAUGH.html), a colluvium, not till.
