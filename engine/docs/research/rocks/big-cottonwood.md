# Big Cottonwood Formation: ribs of quartzite, recesses of argillite

Rock agent `rock-big-cottonwood`, 2026-12-25. Form: `layers/geology/src/forms/big_cottonwood.rs`. **M** measured (the source gives it, or I measured it on the named data), **D** derived, **E** estimate.

## The finding that matters

One dot product names the rock of Mount Olympus. Take the height `s` along the engine's own bed normal (dip 52.7 toward 340.1) from the summit ground. The contact table `OLYMPUS`, with the Mutual and Tintic above it, names the mapped unit on 92 % of 10 m cells within 400 m of the summit anchor along strike, 88 % within 800 m and 75 % within 1500 m (**M**, `layers/geology/tools/olympus_strata.py`; loose ground left out). Always naming the commonest rock scores 47 to 50 %. The table was read from the same map, so this tests that the beds are planar, not that the map is right. Argillite alone is weaker: 68, 59 and 44 % of its cells are found. Past about 800 m, and everywhere south of the canyon, use the map polygons.

| `s` (m, up section) | rock |
|---|---|
| +280 to +600 | Tintic Quartzite |
| +30 to +280 | Mutual Formation |
| -230 to +30 | quartzite (the summit) |
| -310 to -230 | **argillite** |
| -460 to -310 | quartzite |
| -490 to -460 | **argillite** (seen within 400 m of the anchor only) |
| -1250 to -490 | quartzite |
| -1350 to -1250 | **argillite** |
| -1500 to -1350 | quartzite |
| -1580 to -1500 | **argillite** |

Contacts were read in 10 m steps. The engine's `ATTITUDE_ANCHOR` (2800 m) is about 81 m above the ground (2736 m on 3DEP, geoid -16.4 m from EGM2008), so `dot(n_bed, p - anchor) = s - 49 m`.

## Table

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Whole formation | 4,880 m (16,000 ft); may be overestimated because of folds and faults | M | [1], [2] |
| Quartzite package, p10 / 25 / 50 / 75 / 90 | 12 / 30 / 53 / 107 / 185 m, mean 85, n 131 | M | [4], method below |
| Argillite package, same | 24 / 40 / 84 / 155 / 203 m, mean 111, n 109 | M | [4], method below |
| Map area | quartzite 57 %, argillite 43 % (11.6 and 8.7 km2, two sheets) | M | [4] |
| Argillite partings in quartzite | 0.2 to 6 m, median 0.85 m, 17 % of 107.8 m, one per 9.0 m | M | [1] logs 91-13, 91-17, read off the drawings |
| Quartzite between partings | 0.5 to 21.5 m, median about 7 m | M | [1] same logs |
| Quartzite ribs in argillite | 0.4 to 7.3 m, median 1.3 m, 29 % of 57.2 m, one per 8.2 m | M | [1] log 91-16 |
| Argillite between ribs | 1.9 to 15.3 m, median 3.9 m (6 only) | M | [1] log 91-16 |
| Quartzite beds | 0.15 to 2 m; logged 0.02 to 0.05, 0.15 to 0.40, 0.20 m; locally massive | M | [3] p. 62, [1] |
| Quartzite beds p10 / 50 / 90 | 0.23 / 0.45 / 1.2 m | D | hashed splits of 2 m inside those limits |
| Argillite beds | 0.02 to 0.30 m; logged 0.02 to 0.04, 0.04 to 0.10 m | M | [3], [1] |
| Argillite beds p10 / 50 / 90 | 0.023 / 0.045 / 0.11 m | D | hashed splits of 0.3 m |
| Cross-bed sets | 8, 10 to 20, 30 cm; foresets to about 25 deg (one log 30) | M | [1] |
| Tidal laminae | light sand up to 3 mm, layers to about 3 cm; cycles of a few cm to 20 cm, 25 or more pairs, thinning upward | M | [1] |
| Laminae as coded | 24 pairs in 96 mm, 6.4 to 1.6 mm a pair, 55 % light | E | inside the row above |
| Green intervals in purple shale | 1 m thick, 4 to 6 m of purple between | M | [1] |
| Ripples, purple shale | wavelength 3 to 5 cm, height under 0.5 cm | M | [1] |
| Ripples, black shale | wavelength 4.5 to 7 cm, height 1.5 cm | M | [1] |
| Mud cracks | polygons several cm to a few tens of cm, fills up to 2 cm wide | M | [1] |
| Dip near Olympus | 49.6 toward 345.5 (24 symbols, col-rocks' count) | M | [4] |
| Dip, north of the canyon mouth | 47.7 toward 358 (12) | M | [4] |
| Dip, lower canyon, E 436 to 438, N 4496 to 4498 | 57.9 toward 71 (8); [1] says NNW strike, steep NE dip | M | [4] |
| Dip, ridge toward Broads Fork, E 436 to 438, N 4494 to 4496 | 33.2 toward 45 (9) | M | [4] |
| All 172 upright symbols | dips 20 / 50 / 80 deg (p5, p50, p95); 30 more are overturned, 11 vertical | M | [4] |
| Joint sets, attitude | square to the beds and each other: 90 toward 70, 37 toward 160 | E | geometry; [3] cites no regional joint pattern in the neighbouring Little Willow area |
| Joint spacing and opening | not found; coded as spacing about 1 to 2 beds | E | mean spacing goes with bed thickness [5], no ratio given |
| Fallen blocks | quartzite 0.25 / 0.7 / 2.2 m, axes 1 : 0.75 : 0.5; argillite plates 0.04 / 0.15 / 0.5 m, 1 : 0.7 : 0.25 | E | from beds and joints; not measured |
| Quartzite slope p10 / 50 / 90 / 97 | 27 / 38 / 56 / 64 deg; 18 % over 50 deg | M | 4 m cells of 1 m lidar on [4] |
| Argillite slope, same | 25 / 35 / 44 / 51 deg; 4 % over 50 deg | M | same |
| Standing out beside a contact | quartzite +1.7, argillite -1.0 m over the 40 m Gaussian mean; +4.3, -1.6 m over 80 m | M | same, cells within 80 m of both rocks |
| Relief by scale, quartzite | rms 0.23, 0.31, 0.56, 0.97, 1.8 m in the bands ending at Gaussian sigma 1, 2, 4, 8, 16 m | M | 1 m lidar, E 433.8 to 436.4, N 4494 to 4497.6, 16 % covered |
| Relief by scale, argillite | 0.08, 0.11, 0.22, 0.48, 1.3 m | M | same: 2 to 3 times smoother up to 8 m, equal at 32 m |
| Roughness of a face over 1 m | quartzite 4 / 12 / 40 mm, argillite 3 / 10 / 30 mm | E | no source found |

**Method for packages.** From each of 145 upright bedding symbols (dip 25 deg or more) I walked 400 m both ways along the dip on 4 m lidar heights, and measured each unit along that symbol's bed normal. Only units with the other rock on both sides count. Limits: neighbouring walks cross the same unit, 400 m cuts the longest, folds inside a walk are ignored, and a 1:24,000 map drops thin units.

## Colour (linear Rec.709)

| Rock | Value | Kind | Basis |
|---|---|---|---|
| Quartzite, weathered | 0.377 / 0.330 / 0.281 | D | `rock_quartzite_grey` in `measured-optics.md`, not from this formation |
| Quartzite, fresh | 0.459 / 0.388 / 0.311 | D | its 90th percentile |
| Quartzite, stained | 0.342 / 0.232 / 0.183 | D | half grey, half `rock_quartzite_red` |
| Green quartzite | 0.300 / 0.300 / 0.235 | E | no spectrum found; [1] 5 to 10 % or more matrix and sericite |
| Black argillite | 0.103 / 0.105 / 0.103 | D | `rock_argillite_grey` |
| Purple argillite | 0.178 / 0.134 / 0.126 | D | half grey, half `rock_argillite_red` |
| Green argillite | 0.135 / 0.145 / 0.115 | E | no spectrum found |
| Argillite, weathered (row) / stained | 0.139 / 0.128 / 0.115; 0.174 / 0.134 / 0.105 | D | mean of the three; 10th percentile of `rock_shale_brown` |
| Coating shares | see the two rows in code | E | no count was made on a photo |

Words of the sources: quartzite "grayish-white, greenish-gray, and gray, rusty-weathering" [2], "limonitic buff" [3]; argillite "greenish-gray, gray, and reddish- to bluish-purple" [2], "dark grey to black" at Storm Mountain [1], "bluish-grey", some with a silvery sheen [3]. By thirds [2]: bluish-purple argillite with gray quartzite, then gray or greenish-gray argillite with gray and greenish-gray quartzite, then variegated greenish-gray and red argillite with white quartzite. **Sources disagree:** [1] puts most green quartzite in the upper part. The code mixes both; the shares per third are estimates.

## For the collector

- (a) UGS symbols `Zbcq` (quartzite), `Zbcs` (shale and siltstone), `Zbc` (undivided), on M-285DM and OFR-683DM. The state map lumps the formation with Mineral Fork and Mutual (`PCs`, col-rocks' finding), so it cannot tell the two rocks apart.
- (b) Exposed on Olympus from the summit south, both walls of lower Big Cottonwood Canyon for the first 6 miles, and south to the ridge above Little Cottonwood Canyon. Storm Mountain, Broads Fork and Twin Peaks lie just east of both digital sheets: no polygons or symbols there were read.
- (c) At 500 m: dark bands tens of metres wide between pale, steeper ribs, all along one strike. At 5 m: partings of dark argillite about a metre thick every 7 to 9 m of quartzite, cut back into the face. The engine draws neither.

## Wiring

```rust
// layers/geology/src/lib.rs (or forms/mod.rs)
#[path = "forms/big_cottonwood.rs"]
pub mod big_cottonwood;
// rows: big_cottonwood::FORMATION, big_cottonwood::FORMATION_ARGILLITE
// per point, s in mm from the summit ground; h = dot(n_bed, p - ATTITUDE_ANCHOR) in m
let s = (h * 1000.0) as i32 - big_cottonwood::OLYMPUS_GROUND;
let layer = big_cottonwood::strata_at(s, seed); // None: Mutual or Tintic above
```

- On the GPU, bake packages into a table (contacts, `key`, the two rocks, `far`), search it, then do `run_in` per pixel: integers in 32 bits, at most three hashes for the cell, no loop. Blend to `far` once the footprint passes about 1 m.
- Take `h` from `anchor_rel`. `n_bed.w` is reduced modulo 64 beds and cannot name a package.
- Do not lay one attitude over the canyon: `ATTITUDES` turns by 85 deg from Olympus to Storm Mountain. There, take package from the polygons and `run_in` with the local normal.
- `STAND_OUT` is relief that the lidar surface already holds. Add relief only below about 4 m.

## Sources (opened)

1. Chan, M.A., 1993, Sedimentology of the Precambrian Big Cottonwood Formation, [UGS Contract Report 93-1](https://ugspub.nr.utah.gov/publications/contract_reports/CR-93-1.pdf): facies, measured sections, thickness after James (1979).
2. McKean, A.P., 2020, Geologic map of the Sugar House quadrangle, [UGS M-285DM](https://ugspub.nr.utah.gov/publications/maps/m-285/m-285.pdf).
3. Kohlmann, N., 1980, The polymetamorphism of the Little Willow Formation, [University of Minnesota thesis](https://conservancy.umn.edu/handle/11299/220216) (PDF text read), beds near the canyon mouths.
4. UGS map service, [7.5 minute quadrangles](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer), layers 3176, 3177 (M-285DM), 2257, 2259 ([OFR-683DM](https://ugspub.nr.utah.gov/publications/open_file_reports/ofr-683/ofr-683.pdf), Draper).
5. [Fracture spacing and its relation to bed thickness](https://www.cambridge.org/core/journals/geological-magazine/article/abs/fracture-spacing-and-its-relation-to-bed-thickness/2425575CEE23417AFA039EDCEEFA91A3), Geological Magazine: abstract only.

Not opened: USGS Geolex (refused). A search extract of it gives shale units of 50 to 200 ft, inside the range measured here.
