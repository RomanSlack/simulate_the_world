# Greasewood, shadscale, fourwing saltbush (Sarcobatus vermiculatus, Atriplex confertifolia, A. canescens)

Agent `sp-greasewood-saltbush`, 2026-12-25. Code: `layers/shrubs/src/forms/greasewood_saltbush.rs`. For the collector `col-shrubs` and the lane `valley-floor` (`materials/src/steppe.rs`), which draws the salt flats today. **m** measured or stated by the source, **d** derived (sum shown), **e** estimate (my judgement).

## Table

| | greasewood | shadscale | fourwing saltbush | unit | kind, source |
|---|---|---|---|---|---|
| Height, Utah winter range, median of site means (10 to 90%) | 0.72 (0.38 to 0.93), 5 sites | 0.25 (0.22 to 0.31), 8 sites | 0.80 (0.36 to 1.38), 19 sites | m | m [1] |
| Height on flats with groundwater | 0.6 to 1.2, stand averages of five sites [2]; 0.9 to 1.2, Utah clay [3]; 0.76 average, 1.5 tallest [4] | | | m | m |
| Height, species at large | 0.6 to 2.4 [5], 0.9 to 3 [6] | 0.3 to 0.9 [7 8] | 0.3 to 2.1 [9], 0.8 to 2.0 [10] | m | m |
| **Height in the code** (least, median, most) | 0.40, 0.95, 2.20 | 0.15, 0.28, 0.90 | 0.30, 0.80, 2.10 | m | greasewood d: middle of [2 3 4]; shadscale between [1] and [7], e; fourwing m [1] |
| Crown diameter, same sites | 1.03 (0.48 to 1.23) | 0.40 (0.31 to 0.50) | 0.95 (0.33 to 1.61) | m | m [1] |
| Crown diameter over height, median of sites | 1.32 | 1.68 | 1.23 | | d [1] |
| Crown at the median height in the code | 1.25 | 0.47 | 0.98 | m | d: ratio x height |
| Shrub cover of its own community, Utah Lake, 1,380 m | 28.9 +- 14.6 (19 sites) | 16.8 +- 8.7 (15 sites) | not found | % | m [11] Table 2, species cover |
| All shrubs together in those communities | 20.3 +- 10.1 | 14.1 +- 6.0 | | % | m [11] Table 3; lower than its Table 2 for one species above, and I found no reason given |
| Cover elsewhere | 10 to 20, 15 to 25, 30 to 40 [2]; 4.4 to 29.5 [3] | 22, all higher plants, Curlew Valley, Utah [12] | | % | m |
| **Cover in the code** | 0.24 | 0.16 | 0.02 | | greasewood e inside the ranges, shadscale m, fourwing d from its density |
| Plants | 0.52, Utah clay [3] | 0.22 (0.01 to 0.40), densest site 0.95 [1] | under 0.05 [1] | per m2 | m |
| Plants in the code, cover over mean crown area | 0.17 | 0.82 | 0.023 | per m2 | d |
| The other species in its stand | shadscale 0.24% cover | greasewood 2.2% cover | | | m [11] |
| Spacing | "uniform height and spacing" in one habitat [3] | true shrubs "less uniformly distributed" than winterfat [12] | not found | | direction m, strength e |
| Leaf | round in section, narrow, fleshy [6]; to 38 mm [13]; 1.5 mm thick (e) | round to egg-shaped, 6 to 25 mm [7] | 10 to 40 x 2 to 8 mm [10] | mm | m |
| Leaf in the code, length x width | 25 x 1.5 | 14 x 10 | 25 x 5 | mm | middle of the ranges, e |
| Branches | side twigs end as spines, at about 90 degrees [6] | spine-tipped [7]; dense, rounded crown [8] | stout, much branched, no spines [9] | | m |
| Bark | white on new growth, grey to black when old [6]; yellowish grey to light brown, deep grooves [5] | light to dark grey, scaly [8] | whitish [14], thin, grey [9] | | m |
| Main stems at the ground | 3 to 8 | 4 to 9 | 3 to 7 | | e |
| Lowest foliage over height | 0.12 | 0.04 | 0.06 | | e |
| Sexes | on one plant, mostly [6] | separate plants [7] | separate plants, mostly [14] | | m |
| Height above sea level | 1,284 to 1,348 in our area (5 to 95% of Greasewood Flat, `communities.csv`) | 1,220 to 2,130 [8] | 670 to 2,380 [10] | m | m |

## The year

- **Greasewood**: leafless in winter [3 5]. In Snake and Spring Valley bright green and vigorous until mid-June, then it "progressively wilted and turned dull green to yellow" from mid-June to mid-August (**m** [2]). Flowers May to July, fruit July to September: green, then reddish, tan when ripe, 8 to 13 mm across the wing (**m** [3 6]). Budburst and leaf fall as dates: not found; the code has leaves from mid-April to late May and the fall in October (**e**).
- **Shadscale**: new leaves March or April; a small part falls in autumn, most stay through the winter (**m** [7 8]). The large spring leaves drop when water runs short, before late July (**m** [12]). Shares left in the code, 0.65 in August and 0.58 in winter: **e**.
- **Fourwing**: evergreen or not depending on climate; growth starts in mid to late spring; the four-winged fruit (9 to 25 mm) turns dull yellow and may hang on all winter (**m** [10 14]). Leaves left in winter, 0.55: **e**. Only female plants carry the fruit: half in the code (**e**).

## Colour (linear Rec.709)

| | value | source |
|---|---|---|
| Saltbush leaf (shadscale, fourwing) | 0.281 / 0.267 / 0.122 | m, `measured-optics.md` `leaf_saltbush`, one sample, species not given there |
| Greasewood leaf | 0.095 / 0.118 / 0.050 | **stands in**: `leaf_willow`. "Bright green to light olive green" [6], hairless; no spectrum found |
| Greasewood leaf in late summer | 0.150 / 0.140 / 0.050 | e, "dull green to yellow" [2] |
| Grey wood | 0.157 / 0.127 / 0.098 | m, `twigs_dead` |
| Ripe fruit, dry leaf | 0.227 / 0.157 / 0.096 | stands in: `litter_broadleaf` |
| Whole crown from above | none measured | d in code: `crown_rgb`, with the shade factors `sp-big-sagebrush` fitted to measured crowns of sagebrush |

The contrast is what a visitor sees: in June greasewood is a **green** bush, about half as bright as the **grey** saltbushes beside it. In winter it is bare grey sticks while the saltbushes keep leaves.

## What the engine draws today, worst first

Read in the swarm tip 217f56070 (`materials/shaders/include/steppe.slang`, `materials/src/steppe.rs`, `ecology/src/landcover.rs`), `valley-floor` 510f289b and `sage-b2` b4b207c9. No render made.

The tip already tints the shrubs of the saltiest ground a pale grey for shadscale (an estimate, by its comment); Greasewood Flat (salt share 0.60) stays under that ramp's start (0.62) and gets the sagebrush colour. `sage-b2` adds a greener greasewood, not merged. `valley-floor` tried "clear green" (2a089ba9) and dropped it: lime patches with map edges. The crown colour here is far from lime: 0.048 / 0.049 / 0.027 in early June, green hardly above red, and darker than its neighbours.

1. **Sagebrush stands on the greasewood flat.** Greasewood Flat is 272 km2, 10% of the land of the Dive area; in its field plots greasewood is 51% of the listed cover (`composition.csv`, AIM, 28 plots). It has the size, shape and colour of sagebrush there, and shadscale differs by tint alone.
2. **About five times too few crowns seen from above.** `shares()` 0.36 becomes a cell share of 0.62 x 0.36 + 0.03 = 0.25. A cell holds one plant, in lattices of 2.2 m and 1.76 m; my mean crown area from the shader's formulas is 0.33 m2, so 0.25 x (0.33 / 4.8 + 0.33 / 3.1) = **4.4% cover** (**d**; the shader's own mean, `shr * 0.35 * 0.50` straight down, gives the same). Measured: 20 to 29% at Utah Lake, 10 to 40% in Snake and White River Valley. Salt desert: 3.6% against 14 to 17%. Open pans lower the drawn values further.
3. **Too low for greasewood, too tall for shadscale.** `SHRUB_H` = 1.0 m caps every plant and the mean is 0.51 m (**d**). 41% of greasewood plants are taller than the cap; shadscale is a 0.28 m cushion.
4. **No seasons**: the shrubs of `steppe.slang` take no day of the year. Greasewood should be bare from November to mid-April.

## Wiring

Not wired; nothing here was compiled in the engine. `layers/shrubs/src/lib.rs`: `pub mod forms { pub mod greasewood_saltbush; }`. `ShrubKind` (`swarm/col-shrubs`) has no community for salt flats and its lattice draws nothing below `FLOOR_M`, so no constant for it.

`materials/src/steppe.rs` and `steppe.slang` (owner: valley-floor) are where the flats are drawn:

```rust
// community from ecology's name: "greasewood" or "salt desert"; drift hash shared by some 40 m
let s = which(salt_desert, drift, drift & 0xffff | 0x8000_0000);  // kind of the stand: `own` in the middle, never a stranger
let (n, at) = stand(cell, seed, s);                               // 2 m cells; offsets east, north (m)
let kind = which(salt_desert, drift, own);                        // each plant: the rare stranger
let p = plant(cell, k, seed, kind);                               // p.h, p.r, p.axes, p.az, p.stems, p.female
let far = crown_rgb(kind, day);                                   // absolute reflectance, not a ratio to the ground
```

If the shader keeps one plant per cell, the shares that reach the measured cover are (d):

| | cells | plant area | share of cells |
|---|---|---|---|
| greasewood | shift 10 and 12, as now | 1.41 m2 | 0.24 / (1.41 / 4.8 + 1.41 / 3.1) = 0.32 |
| shadscale | shift 9 and 11, half as wide | 0.19 m2 | 0.16 / (0.19 / 1.2 + 0.19 / 0.77) = 0.39 |

`SHRUB_H` 2.2 for greasewood stands (the march gets longer: measure the cost), and `rad` is capped at 0.47 of the cell, 0.83 m in the turned lattice, which trims greasewood taller than about 1.25 m. Hue as a factor on the present `sage` ratio, crown_rgb over the measured sagebrush crown 0.094 / 0.078 / 0.049 (d): greasewood 0.51 / 0.63 / 0.55 in early June, 0.69 / 0.71 / 0.59 in late August, 0.69 / 0.67 / 0.80 bare in winter; shadscale 1.02 / 1.09 / 0.90 and 0.93 / 0.96 / 0.88. Colour, sizes and cover must change together: a green plant at 4% cover will not be seen.

## Tests

8 tests, rustc on the pod (`stw-pod7`): all pass. With eight values set wrong, 6 of the 8 fail. They hold medians of height and crown, cover, spacing, stand purity, spine angle, leaf range and seasons to numbers typed from this table, and the near mean colour to the far one within 3%. In the code greasewood averages 0.98 m, inside the 0.6 to 1.2 m of the stands in [2].

## Not found

Spectra of greasewood leaves or of any whole crown of the three; budburst and leaf fall as dates; stem counts; crown base; leaf area index; leaf shares left in winter as numbers; cover of fourwing stands; a nearest-neighbour index. A Hanford study (Harr and Price 1972) appears to hold greasewood height, cover and leaf area against depth to water, but its PDF could not be opened, so it is not used.

Weak points: shadscale's densest site in [1] (1-22, 0.95 plants per m2) has only 2.3 to 4.5% shadscale cover by line intercept, in a black sagebrush stand; the code gives 16% at 0.82 per m2, as at Utah Lake. So 0.47 m crowns are right for mature plants and too wide for all plants there. greasewood in [1] is five upland sites with few plants; [1] measures the mature plant nearest to fixed marks, so its crowns are larger than an average over all plants. [3] implies less than 0.6 m2 per greasewood (0.295 / 0.52), the code has 1.41, so the code has fewer and larger plants. That choice is mine.

## Sources (all opened)

1. Utah Division of Wildlife Resources range trend reports, 2006 Northern, 2007 and 2012 Central ([2012 Central](https://wildlife.utah.gov/pdf/range-trends/2012_Central_Region_Vol_1_Range_Trend_Report.pdf)). Rows parsed by `sp-rabbitbrush-bitterbrush`; I took the mean over years per site, then the median over sites. Units: inches, plants per acre.
2. Moreo, Laczniak, Stannard 2007, USGS [SIR 2007-5078](https://pubs.usgs.gov/sir/2007/5078/pdf/sir20075078.pdf), table of phreatophytes at the ET sites and p. 20. The table does not say whether percent cover is of shrubs alone.
3. Robertson 1983, Greasewood, Phytologia 54(5), [archive.org](https://archive.org/download/biostor-208254/biostor-208254.pdf).
4. USGS [Professional Paper 491-D](https://pubs.usgs.gov/pp/0491d/report.pdf), Winnemucca, Nevada: terrace stand.
5. Utah State University Extension, [black greasewood](https://extension.usu.edu/rangeplants/shrubs-and-trees/black-greasewood).
6. USDA NRCS Plant Guide, [black greasewood](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_save4.pdf).
7. USDA NRCS Plant Guide, [shadscale](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_atco.pdf).
8. Utah State University Extension, [shadscale](https://extension.usu.edu/rangeplants/shrubs-and-trees/shadscale).
9. Utah State University Extension, [fourwing saltbush](https://extension.usu.edu/rangeplants/shrubs-and-trees/fourwing-saltbush).
10. Utah Valley University, [Atriplex canescens](https://www.uvu.edu/crfs/native-plants/atriplex-canescens.html).
11. Brotherson, Rasmussen, Black 1986, shadscale and greasewood around Utah Lake, Great Basin Naturalist, [archive.org](https://archive.org/download/biostor-239013/biostor-239013.pdf).
12. Bjerregaard, West, Caldwell, Mayland 1984, Great Basin Naturalist 44(2), Curlew Valley, [archive.org](https://archive.org/download/biostor-238996/biostor-238996.pdf).
13. Virginia Tech Dendrology, [greasewood](https://dendro.cnre.vt.edu/dendrology/syllabus/factsheet.cfm?ID=1048).
14. USDA NRCS Plant Guide, [fourwing saltbush](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_atca2.pdf).

FEIS, the Flora of North America and the NRCS site descriptions refused or failed, so none is used.
