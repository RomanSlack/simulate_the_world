# Gambel oak (*Quercus gambelii*, QUGA) in clones

Species agent sp-gambel-oak, 2026-12-25. Form: `layers/shrubs/src/forms/gambel_oak.rs`.
**measured**: the source gives it. **derived**: the sum is shown. **estimate**: judged.

**Lidar** below means our own reading of ten 1 km NEON REDB canopy height tiles (DP3.30015.001 and the terrain tiles DP3.30024.001, 1 m, flight 2026-07, provisional; path in `pipeline/studies/neon_redb_canopy.py`): 7.4 km2 of Red Butte Canyon and its rim, 1,680 to 2,200 m. The lidar does not name species: oak is the main shrub there, but maple, serviceberry and low brush are in these numbers too. "Isolated clones" are 744 patches at least 6 m across, over 0.75 m tall, under 45% cover around them, under 7 m tall, area over convex hull above 0.75 (that last limit cuts the most ragged shapes away).

## Clone

| Quantity | Value | Kind | Source |
|---|---|---|---|
| One clump is one genet | 9 of 10; the tenth held 2; no genet in two clumps | measured | [Chalmers et al. 2015](https://static1.squarespace.com/static/64f75e517b740a22ea513528/t/664e4fdf1c67156ebb5fe7a6/1716408287475/chalmers+and+nadkarni++2015.pdf), Red Butte, 1,660 to 1,790 m |
| Diameter | 7.2 to 18 m, mean 12.6; "width" 8.5 to 24 m, mean 15.9 | measured | Chalmers, table 1 (10 clumps) |
| Diameter, isolated clones over 6 m | 6.2 / 7.9 / 14.5 m (5, 50, 95%) | measured | lidar |
| Diameter in general | 1 to 20 m, rarely over 50 m | measured | Kumar and Rogstad 1998, as cited by Chalmers (not opened) |
| Area | 29 to 198 m2, mean 110 | measured | Chalmers |
| Distance between clumps | 28 to 107 m, mean 64 (the ten sampled ones) | measured | Chalmers |
| Nearest neighbour, centre to centre | 9 / 20 / 65 m (5, 50, 95%) | measured | lidar, isolated clones |
| Long axis over short | 1.2 / 1.6 / 2.4 (10, 50, 90%) | measured | lidar |
| Area over convex hull (1 m pixels) | 0.77 / 0.84 / 0.91 | measured | lidar |
| Outline waves, share of the mean radius, 2 to 6 lobes | 0.34, 0.14, 0.12, 0.09, 0.07 (9 to 13 m clones, medians) | measured | lidar; the form uses 0.30 for two lobes, which gives the axis ratio |
| Long axis against the slope | 47% within 30 degrees of the contour, 23% within 30 of downslope (33% would be chance) | measured | lidar; not in the form |
| Canopy cover of the ground, all brush | 0.57 to 0.71 by 100 m elevation band | measured | lidar: most clones have grown together |
| Open ground by size of opening | 85% in openings over 1,000 m2, 4% in those under 30 m2 | measured | lidar |

## Height from the edge to the middle

The brief expected a dome, tallest in the middle and low at the rim. **The lidar shows a wall and a plateau.** Mean canopy height by metres from the nearest opening of 20 m2 or more:

| metres in | 0-1 | 1-2 | 2-3 | 3-4 | 5-6 | 8-9 | 11-12 |
|---|---|---|---|---|---|---|---|
| all brush (m) | 1.37 | 1.85 | 1.99 | 2.06 | 2.17 | 2.34 | 2.51 |
| patches 3 to 6 m tall (m) | 2.35 | 3.05 | 3.19 | 3.16 | 3.08 | 3.10 | 3.21 |
| isolated clones, 14 to 20 m, share of the top | 0.48 | 0.63 | 0.67 | 0.68 | 0.63 | | |

The slow rise in the first row comes from tall patches being larger; inside patches of one height it is gone. Form (derived, least squares by hand): `rim(d) = 1 - 0.5 exp(-d / 0.8 m)`, means 0.715, 0.918, 0.977 for the first three metres.

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Top of a clone (95% of its columns) | 1.5 / 2.7 / 5.3 m (10, 50, 90%) | measured | lidar, isolated clones |
| Top against diameter | r = 0.24, top ~ d^0.18 | measured | lidar |
| Mean column over top, isolated clones | 0.55 / 0.67 / 0.80 | measured | lidar |
| Mean stem height in ten clumps | 1.0 to 2.1 m, mean 1.5 | measured | Chalmers: low clones at 1,660 to 1,790 m are real |
| Range over the species | 1 m patches to 23 m trees | measured | [Clary and Tiedemann 1993](https://archive.org/download/biostor-239151/biostor-239151.pdf) |
| Typical | 6 to 30 ft (1.8 to 9.1 m) | measured | [USU range plants](https://extension.usu.edu/rangeplants/shrubs-and-trees/gambel-oak.php) |
| Median canopy column by elevation, 1,700 to 2,100 m | 3.8, 3.1, 2.9, 2.6, 2.1 m per 100 m band | measured | lidar, all brush; isolated clones show no such trend, so the form has none |
| Height and age | shrub-form stems stop growing taller after about 50 years, tree-form at about 100 | measured | Clary and Tiedemann 1993, Ephraim |
| Height variation inside closed brush | SD over mean 0.41 within 15 m; correlation 0.70, 0.39, 0.19, 0.05 at 1 to 4 m | measured | lidar |
| Clone growth outwards per year | not found | | |

## Stems

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Density, clumps of 1.5 m stems | 1.6 to 5.5 per m2, mean 3.0; diameter 4 to 7 cm | measured | Chalmers |
| Density, stems of 3.6 to 11.7 cm | 0.5 to 3.4 per m2 of clone | measured | [Clary and Tiedemann 1986](https://www.osti.gov/biblio/5364767-distribution-biomass-within-small-tree-shrub-form-quercus-gambelii-stands), abstract |
| Density by height | 3.0 (h / 1.5 m)^-1.46 per m2 | derived | through 3.0 at 1.5 m, and 0.5 at 11.7 cm, which is 5.1 m at 0.0229 |
| Diameter at breast height over height | 0.015 / 0.023 / 0.033 | measured | FIA, 6,947 stems, [crown-allometry.md](../crown-allometry.md) |
| Leafless foot | 0.40 of the height (0.25 to 0.65) | measured | FIA, same |
| Standing dead | 16% of stems over 12.7 cm, half of them broken | measured | FIA, same; used for thin stems too (estimate) |
| Bark | grey, deeply furrowed, scaly | measured | USU range plants; reflectance 0.098 / 0.085 / 0.058 is one lichened oak sample ([measured-optics.md](../measured-optics.md)); the form's 0.110 / 0.098 / 0.076 is an estimate, greyer |

## Leaves and days

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Length | 6 to 18 cm (2.5 to 7 in); "about 5 in" | measured | [USU tree browser](https://extension.usu.edu/treebrowser/catalog/oak-gambel-scrub-rockymt-white), USU range plants. The brief says 7 to 12; the form uses 11 |
| Lobes | 7 to 9, rounded, deeply cleft | measured | both USU pages |
| Leaf, reflectance / transmittance | 0.068 / 0.097 / 0.044, 0.059 / 0.084 / 0.002 | measured on other white oaks | measured-optics.md, `leaf_white_oak` |
| Upper side dark green, shiny; under side pale, dull, somewhat hairy | | measured | both USU pages; reflectance of the under side not found |
| Canopy from above | 0.038 / 0.046 / 0.024 (sunlit pixels 0.044 / 0.054 / 0.026) | derived | NEON oak pixels 0.030 / 0.054 / 0.026 in bands (shrubs README) through `bands_to_rgb` |
| Leaf-out | bud break day 116, full leaf day 143 at the South Rim of the Grand Canyon | measured, elsewhere | [NPS](https://www.nps.gov/articles/000/ips-phenology-and-climate-change.htm). For the Wasatch not found; days 125 and 150 are an estimate |
| Colour in autumn | orange-yellow, yellow or reddish brown | measured | both USU pages |
| Leaves left, 2013 | 97, 92, 81, 57, 29, 1% on days 261, 273, 281, 291, 295, 302 | measured | Chalmers, table 2 |
| Half fall by clone | day 279 to 296, mean 291, SD 5.7 | derived | interpolated in table 2, 11 columns. The genet explains most of it |
| Turn day | 272 at 2,100 m, 8 days earlier per km up | measured | autumn lane's satellite fit (swarm/autumn, `phenology.rs`); that leaf fall shifts by the same 8 days is an estimate |
| Elevation | best 1,700 to 2,300 m in Utah; 4,000 to 8,000 ft | measured | Clary and Tiedemann 1993; USU range plants |

## The engine's constants

| Constant | Engine | Measured | Verdict |
|---|---|---|---|
| `CROWN_CELL_M` | 2.0 | height maxima 4.24 m apart in the lidar; a port of the lattice sampled at 1 m gives 4.23 (2.0 m), 3.71 (1.5 m), 3.27 (1.0 m) | keep. Smaller crowns would be less like the lidar; lobes under 1 m are below what it can see |
| `THICKET_COVER_IN` | 0.92 | 0.918 of 1 m columns inside closed brush are over 0.5 m | keep, no longer UNVERIFIED |
| `H_CLASS` | 1.3, 2.5, 4.5, 9.0 | column means 1.25, 2.47, 4.27, 8.32 | within 8%, keep |
| `Crown::of` height at the edge | x0.45 to 1 with the patch probability, then x0.70 to 1.20 over a noise margin of 1.6 | x0.6 at 0.2 m, level by 2 to 3 m | in noise units, metres not measured; use `rim` where a distance is known |
| `CLONE_RIM_M` (shrubs-b2) | 7.0, from 0.45 m | level by 2 to 3 m | too domed: 0.27 of the top at 0.5 m where the lidar has about 0.7 of the plateau |
| Autumn `FALL[Oak]` (swarm/autumn) | 8 to 42 days after the turn: half the leaves gone on day 300 at 1,725 m | day 291 | 9 days late, and a clone empties in about 15 days, not 34. [2, 28] gives day 290 |
| `species.rs` `GAMBEL_OAK.dbh_over_h` | 0.05 | 0.023 | stems twice too thick |
| `species.rs` `GAMBEL_OAK.crown_base` | 0.03 | 0.40 inside a clone, leafy to the ground at the rim | no stems to be seen |
| `species.rs` `GAMBEL_OAK.bark` | 0.20 / 0.19 / 0.17 | 0.098 / 0.085 / 0.058 (one sample) | about twice too bright |
| `species.rs` height 2 to 5 m, blade 10.5 cm, leaf reflectance and transmittance | | | inside the table |

## Tests

`rustc --edition 2024 -O --test` on the pod, 8 pass (about 2,000 clones each): area and diameter; axis ratio 1.67 and hull ratio 0.83 on 1 m pixels; tops 1.5 / 2.6 / 5.3 m; rim by metre; 2.4 stems per m2 in low clones; leaf fall within 10 points of table 2; ground cover equals the wanted cover, and mean height the far mean, within 3%. Height and hull tests failed on their first, wrong numbers. Nothing here has been rendered.

## Wiring

Copy `kinds.rs` from `origin/swarm/col-shrubs` beside `forms/` (not committed here), then:

```rust
// lib.rs
pub mod kinds;
pub mod forms { pub mod gambel_oak; }
// forms/gambel_oak.rs: replace the two `kinds` lines by `use crate::kinds::*;`, and drop the local pcg3d
// kind table: forms::gambel_oak::GAMBEL_OAK
```

1. Cheap, for any lane that knows metres from the clone's edge: crown height = top x `rim(d)`, foot = 0.40 x closure of the canopy around the crown.
2. Whole clones, CPU placement: `oak_at(face, i, j, x, y, seed, cover)` with the level 20 cell of the crown (`key.i >> 12`) and the crown's place in it in 2^-8 m. `cover(i, j)` is the oak share of the 38 m cell (`i >> 2`) times 256. `owner` gives `tone_q8`, `hue` and `fall_days`; None means grass.
3. Cost of 2: 25 cells a point, three hashes each, and 32 edges for each clone that covers it. For the shader, bake owner and margin into a page instead of running it per pixel.
4. Far views: `MEAN_RGB` and `far_canopy_m(cover)`.
