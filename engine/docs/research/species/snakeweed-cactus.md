# Broom snakeweed and plains prickly pear

*Gutierrezia sarothrae* (GUSA2) and *Opuntia polyacantha* (OPPO), the two small plants between the sagebrush on the dry benches of the Wasatch Front. Code: `layers/shrubs/src/forms/snakeweed_cactus.rs`. **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (judgement).

**Native** (ADR 0004): both, in Utah, by USDA PLANTS and Kew's WCVP as recorded in `layers/ecology/data/species.csv`. For Salt Lake County itself: a list by county was not found; the Division of Wildlife plots below hold both from Ogden to Provo.

## Sources

- **DWR**: Utah Division of Wildlife Resources range trend reports, [2006 Northern](https://wildlife.utah.gov/pdf/range-trends/2006_Northern_Region_Range_Trends_Report.pdf), [2007 Central 1](https://wildlife.utah.gov/pdf/range-trends/2007_Central_Region_Vol_1_Range_Trends_Report.pdf), [2012 Central 1](https://wildlife.utah.gov/pdf/range-trends/2012_Central_Region_Vol_1_Range_Trend_Report.pdf). "Browse Characteristics" (plants per acre; mean height and crown of mature plants) as read by script for `rabbitbrush-bitterbrush.md`, and "Canopy Cover, Line Intercept" read by a new script. All units of the three reports. Sizes are statistics over plot means, one value per plot. The tables name the cactus "Opuntia sp." in 520 of 547 rows.
- **INAT**: [iNaturalist](https://api.inaturalist.org/v1/observations/histogram) counts by week of plants marked "flowering", box 39.9 to 41.5 N, 112.6 to 111.2 W, read 2026-12-25; and 15 photographs of each plant from the same box.
- **UVU**: [Utah Valley University, snakeweed](https://www.uvu.edu/crfs/native-plants/gutierrezia-sarothrae.html). **USU**: [Utah State University range plants](https://extension.usu.edu/rangeplants/shrubs-and-trees/broom-snakeweed.php). **YAV**: [University of Arizona, Yavapai](https://yavapaiplants.extension.arizona.edu/gutierrezia-sarothrae).
- **NPS**: [Arches National Park](https://www.nps.gov/arch/learn/nature/cactaceae_opuntia_polyacantha.htm). **VT**: [Virginia Tech dendrology](https://dendro.cnre.vt.edu/dendrology/syllabus/factsheet.cfm?ID=892). **JV**: [Conservation Garden Park, West Jordan](https://conservationgardenpark.jvwcd.gov/plants/1102/plains-pricklypear).
- **REB**: [Rebollo et al. 2005](https://opuntiads.com/records/polyacantha-refuge-in-grazed-short-grass-steppe.pdf), clumps in Colorado shortgrass steppe (searched for clump size and cover, not read whole).
- **OPT**: `docs/research/measured-optics.md`.
- Not read: FEIS and Flora of North America refuse automated reading. Their numbers are not used.

**Bias.** DWR plots are grazed deer and elk winter range of 1983 to 2012, and only 14 of the 183 with an elevation lie below 1,585 m. Snakeweed comes in after fire (UVU), so the ground of about 1840 may have held less: not found. Elevations were attached to plots by script and not checked one by one.

## Size and shape

| quantity | snakeweed | prickly pear | kind, source |
|---|---|---|---|
| plots with sizes (readings) | 126 (494) | 90 (334) | M, DWR |
| height, m: 10%, median, mean, 90%, largest | 0.156, 0.215, 0.220, 0.289, 0.394 | 0.089, 0.127, 0.125, 0.165, 0.203 | M, DWR |
| crown or clump width, m: same | 0.191, 0.257, 0.276, 0.385, 0.635 | 0.203, 0.279, 0.296, 0.438, 0.622 | M, DWR |
| width over height | 0.276 / 0.220 = 1.26 | 0.296 / 0.125 = 2.4 | D |
| rank correlation of height and width | 0.77 | 0.52 | D, DWR |
| mean crown area, m2 | 0.0654 | 0.0767 | D, mean of pi/4 width squared over plots |
| height, species at large, m | 0.06 to 0.90 (UVU), 0.20 to 0.71 (USU) | 0.05 to 0.20 (NPS), to 0.6 (VT) | M |
| width, at large, m | 0.6 (YAV) | 0.3 to 3 (NPS), to 1.2 (VT) | M |
| clumps in Colorado | | mean area 0.74 m2, about 15 cm tall | M, REB: ten times the area of Utah's |
| growth form | many erect, slender, brittle stems (UVU), rounded crown of fine twigs (YAV), flat-topped flower clusters (USU) | low clump, pads on pads | M |
| leaf, mm | 20 to 70 by 1 to 3 (UVU) | none | M |
| flower heads | bracts 3 to 4.5 by 2 to 3.5 mm; 3 to 7 rays of 2 to 5 mm (UVU) | flower 50 to 80 mm (NPS), 51 mm across (VT) | M |
| pad | | up to 152 mm long, under 25 mm thick (VT); drawn 60 to 115 by 0.8 of that | M; drawn size E |
| spines, areoles | | spines to 63 mm, areoles about 38 mm apart (VT); drawn 40 and 30 mm | M; drawn E |
| stems from the ground | 60 | | E |
| pads per clump | | about 11 | D, from the cover below and the pad size |

## Where and how much

| quantity | snakeweed | prickly pear | kind, source |
|---|---|---|---|
| plots that hold it, last reading, of 185 | 116 (63%) | 77 (42%) | M, DWR |
| plants per m2 there: 25%, median, 75%, 90%, largest | 0.020, 0.072, 0.25, 0.43, 1.48 | 0.015, 0.030, 0.11, 0.30, 0.78 | M, DWR |
| mean over all plots, last reading | 0.114 | 0.042 | M, DWR |
| mean over all readings since 1992 | 0.229 | 0.044 | M, DWR |
| largest over smallest count on one plot: median, 90% | 4.0, 16 | 1.7, 2.7 | D, DWR: snakeweed comes and goes |
| line intercept cover, mean of 181 plots | 0.495% | 0.179% (sagebrush 8.1%) | M, DWR |
| same where present: median, 90%, largest | 0.46, 2.7, 7.5% | 0.17, 1.75, 6.0% | M, DWR |
| cover of the crown itself | 0.495 / 0.84 = 0.59 | 0.179 / 0.48 = 0.37 | D, intercept over (last count times crown area) |
| plots with it, 1200 to 1585, to 1829, to 2012, to 2200, to 2500, above, m | 86, 76, 66, 68, 14, 0% | 21, 45, 61, 60, 43, 0% | M, DWR, any reading since 1992 |
| rank correlation of the two over plots | 0.02 | | D: they are placed independently |

Presence by band is scaled to the last reading (116 / 126 and 77 / 90). The densest knot of the table is lowered (1.48 to 1.20, 0.78 to 0.64 plants per m2) so that the mean of the quantile curve is the measured mean. Stretches of one density are 64 m wide (E).

## Calendar

| quantity | snakeweed | prickly pear | kind, source |
|---|---|---|---|
| plants marked flowering, count | 75 | 54 | M, INAT |
| week of the first 10%, half, 90% | 32, 36, 42 | 22, 24, 26 | D, INAT |
| the same as days (week w is day 7w - 3) | 221, 249, 291 | 151, 165, 179 | D |
| other sources | August to October (USU), July to November in Arizona (YAV) | May and June (JV) | M |
| drawn: opens, all open, starts to fade, over | 200, 235, 258, 312 | 143, 156, 168, 190 | D, fitted to the days above |
| winter | stems die back, broom-like (USU); of 23 plants marked as in seed, 16 were seen in weeks 1 to 17, so dry heads last to April | evergreen pads; winter colour not found | M |

## Colour (linear Rec.709)

| quantity | value | kind, source |
|---|---|---|
| snakeweed leaf and green stem | 0.125 / 0.145 / 0.050 | E. No spectrum found. Green pixels of 15 photos: red over green 0.73 to 0.91, blue over green median 0.33 (only pixels greener than red were counted). Level: a little below rabbitbrush leaf 0.155 / 0.165 / 0.095 (OPT) |
| snakeweed flower | 0.62 / 0.49 / 0.03 | E. Yellow pixels of the photos: green over red 0.64 to 0.98, median 0.80, blue over red about 0.05 |
| yellow share of the crown in full bloom | 0.40 from above | E. Side and oblique views of whole plants: 0.40, 0.18, 0.35, 0.13 |
| snakeweed in winter | 0.30 / 0.23 / 0.14 | E, near cured grass 0.295 / 0.201 / 0.100 (OPT); older stems greyish tan (UVU) |
| pad skin | 0.100 / 0.125 / 0.060 | E. Photos: red over green 0.67 to 0.93 |
| spines | 0.50 / 0.47 / 0.40, over 15% of the pad | E |
| flowers of the prickly pear | yellow 0.64 / 0.58 / 0.14 in half of the clumps, pink to magenta 0.52 / 0.06 / 0.20 in the other | share M from 14 photos (7 and 7; one red one left out); colours E |
| share of the pads under flowers | 0.08 | E |

## What the engine draws now

Read 2026-12-25 on `6d5471657` and lane `sage` (`c9e71aa1a`): neither plant, anywhere. The only mentions are rows in the ecology tables (snakeweed holds 3.0% of the plant cover in the BLM plots of the upland big sagebrush community, `composition.csv`). What a visitor misses, most visible first:

1. **Close by, from mid August to mid October**: hand-wide yellow domes between the sagebrush. In lane `sage` the only yellow in the autumn steppe is the 1 crown in 16 that is rabbitbrush, three times as tall as snakeweed.
2. **The small size class is empty.** Lane `sage` goes from sagebrush (0.60 m) to grass. Snakeweed is 0.22 m, a cactus clump 0.13 m, and on two plots of three one of them stands about every 4 m.
3. **Spiny clumps** on open ground, with yellow or magenta flowers for three weeks in June.

From afar it changes little: 0.5% cover on average. Only the densest plots (7.5% cover, 0.4 of it yellow) would tint a slope in September, by about 3% of the ground.

## Wiring

For `col-shrubs`: `pub mod snakeweed_cactus;` in `src/forms/mod.rs`, and replace the two `#[path]` lines and `use kinds::*;` by `use crate::kinds::*;` (in the tests too it comes through `super::*`). **Do not add `SNAKEWEED` to `table::KINDS`**: its share is 0, and the 2 m crown lattice holds at most 0.25 plants per m2, where the densest plots have 1.48. In the steppe drawer, for each 0.5 m cell within about 40 m, `face`, `i`, `j` being the cell on the cube face:

```rust
let c = [face, i, j];
if let Some(p) = plant(c, seed, elev_m) {            // skip cells under a sagebrush crown
    let [h_mm, w_mm] = size_mm(p, c, seed);
    let rgb = colour(p, c, seed, day);               // whole plant; near: SNAKEWEED.refl and accent
    let parts = (p == Plant::PricklyPear).then(|| pads(c, seed));
}
```

Far cover of a kind: `density_m2(p, elev_m) * MEAN_CROWN_M2[p] * CROWN_FILL[p]`, colour `mean_colour(p, day)`. `elev_m` must come from integer data: a rounded float could let two machines disagree on a plant at a limit. `plant` hashes 13 addresses per cell; `density` depends only on the stretch, so a drawer can look it up once per 2 m and compare `u` itself.

## Tests

`rustc --test` on pod 7 with `kinds.rs` of `swarm/col-shrubs`, eight tests, all pass in 0.6 s. The expected numbers are typed from the sources, not taken from the constants. Got: snakeweed height 0.156, 0.215, 0.288 m and width 0.191, 0.257, 0.384 (10%, median, 90%); prickly pear 0.089, 0.127, 0.164 and 0.203, 0.279, 0.438; plants per m2 0.119 and 0.043; open on days 222, 251, 285 and 152, 164, 179; 10.7 pads per clump covering 0.371 of it.

Ten wrong values were put in one at a time, and each made a test fail: snakeweed 10% taller, cactus 6% wider, snakeweed bloom 14 days late, cactus bloom 10 days late, 20% denser, more ground with snakeweed, a wrong mean height for the drawer, clump 10% too low, 18% more pads, a quarter of the yellow.

Weak spots: `far_cover_is_the_line_intercept` allows 0.55 to 1.15 of the measured cover (snakeweed comes out at 0.94, prickly pear at 0.68, because counts and crowns were measured on different plants). Pads beyond the first standing ones lie or lean on the ground without a parent, so a branching clump is only suggested. Colours, stem count and pad size are held to estimates. Not rendered, not built inside the crate. Single plants are assumed to spread as plot means do, which makes the extremes too tame.
