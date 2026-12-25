# Tintic Quartzite (Cambrian), Mount Olympus

2026-12-25, lane rock-tintic. Form: `layers/geology/src/forms/tintic.rs`. Neighbours below it: Mutual Formation and
Big Cottonwood Formation (their own files). Values are **measured** (the source gives it, or this lane measured it on
the lidar or map), **derived** (sum shown) or **estimate** (judgement).

## Three findings

1. **The dip is 47 deg, not 52.7.** Three measurements agree for the Tintic itself, and the rocks behind it are steeper:

   | rock on Mount Olympus | map symbols within 2 km | planar 1 m lidar facets steeper than 40 deg | mapped base, draped on the lidar |
   |---|---|---|---|
   | Tintic (Ct) | 47.4 toward 342.5 (n 10, rms 9 deg) | **45.5 toward 340.2** (44 times uniform) | **47.9 toward 339.4** (n 253, median misfit 3.0 m) |
   | Mutual (Zm) | 50.0 toward 337.9 (n 8, rms 15 deg) | 59.1 toward 337.1 (29 times) | - |
   | Big Cottonwood quartzite (Zbcq) | 55.7 toward 343.9 (n 9, rms 15 deg) | 60.2 toward 341.7 (16 times) | - |

   The engine's 52.7 toward 340.1 is the dominant lidar plane of all three together (scout-fracture). The direction is right. Over 500 m of level distance down the
   dip, 52.7 against 47 deg parts by 500 (tan 52.7 - tan 47) = 120 m of height. The steeper dip of the rocks below fits the
   unconformity the map text describes. (The facet column leaves out slopes under 40 deg, which pushes its dips up a little.)
2. **The steep cliffs in the photo are mostly not Tintic.** Line of sight from the vv014 camera over the lidar (5 m grid) with the
   UGS polygons, share of the picture area of faces inside the frame:

   | faces steeper than | Tintic | Mutual | Big Cottonwood quartzite |
   |---|---|---|---|
   | 40 deg | 82 % | 16 % | 2 % |
   | 50 deg | 53 % | 42 % | 5 % |
   | 60 deg | 22 % | 70 % | 8 % |

   By the map, the sheets are Tintic and most of the steep walls are Mutual (not compared with the photo), "grayish-red to red-purple quartzite and argillite" [1].
   The summit point 40.6566, -111.7712 lies on Big Cottonwood quartzite. This assumes the 1:24,000 map lines are right to tens of metres.
3. **From the valley one looks at bed tops.** 64 % of the visible Tintic steeper than 40 deg lies within 15 deg of the bedding
   (73 % within 20). So the face is long smooth sheets that step down by a bed, with clefts straight down them. Bedding shows as lines only on
   the steep risers and side walls.

## Table

| quantity | value | kind | source |
|---|---|---|---|
| thickness of the formation | 300 to 400 m in the Sugar House quadrangle; about 240 m east of Alta | measured (estimated by the mapper) | [1], [2] |
| rock | white to pinkish-gray, moderately to well sorted, fine- to coarse-grained quartz sandstone, well cemented; feldspathic in the lower part | measured | [1] |
| bedding | "thin- to thick-bedded with widespread cross-beds" | measured | [1] |
| bed thickness, range | 0.013 to 1.8 m (half an inch to 6 ft; Ophir, 60 km south-west) | measured | [3] |
| strata between shale partings, upper part | 0.15 to 1.5 m (6 in to 5 ft; East Tintic Mountains) | measured | [4] p. 15 |
| bed thickness p10 / median / p90 | 0.12 / 0.45 / 1.3 m | estimate inside those ranges (0.48 m is the geometric mean of 0.15 and 1.5) | |
| shale partings | 6 to 76 mm (1/4 to 3 in), mostly in the upper part | measured, East Tintic | [4] p. 15 |
| cross-beds | common; low angle; dip west once the beds are laid level; the cross-bedded layers weather to a fluted surface | measured | [2] p. 10, [5] |
| cross-bed angle 8 to 22 deg, 40 % of beds over 15 cm | | estimate ("low angle" is all the source says) | [5] |
| set thickness of cross-beds | not found (Hall 1981, BYU thesis on Rock Canyon, not online) | | |
| attitude on Mount Olympus | 47 deg toward 340.7 (mean of the three rows above) | derived | [6], [7] |
| height over the base, NAVD88 | z = 3067.4 + 0.3884 E - 1.0354 N on the contact, E and N in m from 40.6566, -111.7712 (UTM 12N grid) | measured, valid 900 m W to 600 m E, 300 m S to 1200 m N | [6], [7] |
| base | conglomerate, pebbles usually 5 cm (2 in), largest 13 cm (5 in); then 9 m (30 ft) of coarse pebbly sandstone tinged purple; a 0.3 m pebble bed 15 m (50 ft) up. American Fork | measured | [2] p. 11 |
| pebble beds higher up | lenses in the lower part; 0.08 to 0.6 m thick, pebbles of milky quartz (over 95 %) in East Tintic | measured | [1], [4] p. 16 |
| clefts on the slab | run straight down the dip: 75 % of cleft pixels within 15 deg of it, no second direction. Water also runs that way, so this does not prove a joint set | measured | [7] |
| spacing of clefts deeper than 0.33 m | one per 102 to 188 m along strike | measured by scout-fracture (`tools/joint_survey.py`), not repeated | |
| joint sets, attitude | square to the beds, across and along strike (planes dip 90 toward 70.7 and 43 toward 160.7) | first: derived from the clefts; second: estimate | |
| joint spacing p10 / median / p90 | 0.2 / 0.6 / 1.8 and 0.3 / 0.9 / 2.7 m | estimate. No published measurement found. "Prominently jointed", "blocky, linear masses" [4] p. 17 | |
| opening of joints | 1 to 30 mm | estimate | |
| fallen blocks: middle axis over joint spacing | 1.37 (0.95 to 1.86) | derived: median and p10 to p90 of 15 pairs in their table 2 (California, no quartzite) | [8] |
| axis ratios b/a, c/a | 0.63, 0.31 | derived, medians of the 11 pairs with all axes | [8] |
| block, long axis p10 / median / p90 | 0.3 / 0.8 / 2.0 m | estimate: 1.37 x a spacing of 0.35 m between joints of any set / 0.63 = 0.76 m | |
| largest recent block near here | 1.5 x 1.4 x 1.4 m, Olympus Cove 1994, but it was **Weber** Quartzite | measured | [9] |
| fresh colour | "white- to pinkish-gray": pinkish gray 5YR 8/1 is 0.633 / 0.564 / 0.523 | derived: mean of Munsell 5YR 8/2 and N 8, [10], C to D65 (Bradford) | [1] |
| weathered colour, words | "dark-yellowish-orange weathering"; "bedding planes and joint faces are as a rule thinly coated with iron oxide, so that large outcrops viewed from a distance appear to have an orange hue, but the general tones are light" | measured | [1], [2] p. 10 |
| dark yellowish orange, 10YR 6/6 | 0.469 / 0.263 / 0.080 | derived, as above | [10] |
| weathered face | 0.400 / 0.313 / 0.231 | derived: 3/4 `rock_quartzite_grey` (0.377 / 0.330 / 0.281) + 1/4 of 10YR 6/6; the weights are an estimate | measured-optics.md |
| iron-stained face | 0.388 / 0.198 / 0.083 | derived: mean of 10YR 6/6 and `rock_quartzite_red` | measured-optics.md |
| iron spots | rusty pits about 6 mm (1/4 in) across, evenly spread, on some faces | measured | [2] p. 10 |
| shares: fresh 0.04, stained 0.14, varnish 0.15, dark lichen 0.26, yellow-green lichen 0.08 | | estimate, fitted so that 0.93 x the mean lands within 10 % of the satellite's 0.241 / 0.198 / 0.138 | measured-optics.md |
| roughness over 1 m | 2 / 4 / 10 mm rms | estimate | |
| weathering form | medium beds: blocky, linear outcrops; massive beds: bold, rounded contours; vertical beds: serrated ridges | measured, East Tintic | [4] p. 17 |

## For the collector

- (a) Map symbol Ct on UGS M-285DM / OFR-687 (Sugar House). The state map (SGMC) unit is `CA1;5`; geology's class 2
  "quartzite-sandstone" lumps it with the Mutual and Big Cottonwood quartzites. The UGS polygons separate them: MapServer
  `GeolMap/7_5_Quads`, layer 3177, field `UnitSymbol` (Ct, Zm, Zbcq, Zbcs).
- Of the Tintic polygons (262 ha), the engine's rock field calls 53 % quartzite, 30 % carbonate and 17 % loose ground (measured by rock-ophir).
- (b) Exposed on the whole north and north-west slab of Mount Olympus and in Neffs Canyon. The Draper report (OFR-683) does not mention it.
- (c) Expected from map and lidar, not checked on a photo. First at 500 m: smooth pale sheets at 47 deg stepping by a bed, straight dark clefts down the dip, red-purple walls (Mutual) behind them.
  At 5 m: a thin orange film on bed tops and joint faces over a nearly white break, fluted cross-beds on the edges of beds.

## Engine against table

| engine | value | verdict |
|---|---|---|
| `BED_DIP` (geology `lib.rs`), `joints::BED` (scout-fracture) | 52.7, 340.1 | dip 5.7 deg too steep for the Tintic; azimuth right |
| `SPACING_BED`, `QZ_BED` | 1.5 m, even | near the measured maximum of 1.8 m; use uneven beds with a median of 0.45 m |
| `JOINT_A_NORMAL_AZ` | 17.9 (B: 107.9) | wrong for the slab: its clefts need a normal at 70.7 (B: 160.7). It is the mean direction the cliffs face, not a joint |
| joints 2.0 and 3.5 m | | inside the estimated range's upper end; no source decides it |
| B joints vertical (`attitude()`) | horizontal normal | the block frame of `rockface.slang` and scout-fracture's network (square to the beds) is the better one |
| scout-fracture beds 32, 8, 2.5, 0.7, 0.2, 0.06 m | nested | 0.7 and 0.2 m are the real beds; the larger ones are groups |
| `rf_palette` body 0.385 / 0.275 / 0.215, iron 0.370 / 0.200 / 0.138 | | body close to the weathered face here, a little redder; iron is less orange than the map's 10YR 6/6 |

## Wiring

```rust
// lib.rs
pub mod formation;
pub mod forms { pub mod tintic; }
// forms/tintic.rs, first line: `use crate::formation;` instead of the #[path] line
// attitude for drawing the Tintic only, see below: (47.0, 340.7)
const JOINT_A_NORMAL_AZ: f64 = 70.7;
```

**Do not change the shared `BED_DIP` alone.** rock-big-cottonwood names the units from the height across the beds taken with 52.7 toward 340.1
(92 % agreement with the map within 400 m of the summit); its band limits hold for that plane only. Keep 52.7 for naming the units and give the
Tintic its own attitude for drawing, or fit the bands again. By unit: Mutual 59 toward 337,
Big Cottonwood quartzite 60 toward 342 (lidar facets). A changed dip moves every joint block, so the rock pictures must be judged again.
`height_over_base` takes NAVD88; terrain pages hold ellipsoidal heights, so remove the geoid height first. `bed` needs a loop of 7 splits without
`break` in Slang (carry a `done` flag).

## Sources (all opened)

1. [UGS OFR-687, Sugar House quadrangle](https://ugspub.nr.utah.gov/publications/open_file_reports/ofr-687.pdf), p. 19
2. [Calkins and Butler 1943, USGS PP 201](https://pubs.usgs.gov/pp/0201/report.pdf), p. 10 and 11, Cottonwood-American Fork area
3. [USGS Geolex, Tintic references](https://ngmdb.usgs.gov/Geolex/UnitRefs/TinticRefs_10887.html), Ophir district summary
4. [Morris and Lovering 1961, USGS PP 361](https://pubs.usgs.gov/pp/0361/report.pdf), p. 13 to 18
5. [BYU Geology, Cambrian ocean: the rocks](https://geology.byu.edu/cambrian-ocean-the-rocks), Rock Canyon
6. [UGS map service, Sugar House M-285DM](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer/3162), layers 3176 (symbols, most from Crittenden 1965) and 3177 (units)
7. USGS 3DEP 1 m lidar, 2023 Salt Lake County, with [6]; computed by this lane
8. [Verdian and others 2021, Earth Surface Dynamics 9, 1073](https://esurf.copernicus.org/articles/9/1073/2021/), table 2
9. [Black 1994 in UGS RI-228](https://ugspub.nr.utah.gov/publications/reports_of_investigations/ri-228.pdf), p. 10
10. [Munsell renotation data, RIT](https://www.rit-mcsl.org/MunsellRenotation/real.dat). The map text does not give Munsell codes; 5YR 8/1 and 10YR 6/6 are the rock-color chart's usual codes for those names (from memory).

Not read: the unit text of GQ-379 (Mount Aire) and GQ-377 (Draper, Crittenden); the files online hold only cover text.
