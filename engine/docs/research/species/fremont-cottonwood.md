# Fremont cottonwood (Populus fremontii, POFR2)

Written 2026-12-24 by sp-fremont-cottonwood. Form: `layers/trees-broadleaf/src/forms/fremont_cottonwood.rs`.
**measured**: the source gives it. **derived**: computed here from a source. **estimate**: judgement.

## Main finding

The engine draws every size by scaling five 20 m veterans. A 4 m sapling gets a 22 cm trunk (measured saplings: about 4.4 cm, .011 of the height) and a veteran's low fork and wide crown. Its leaves are right: the shader keeps their size and draws fewer. Real cottonwoods stop growing taller at about 60 years and keep thickening, so young and old need two shapes.

## Size

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Height, trunk over 60 cm (n = 63), 10 / 50 / 90% | 14.0 / 16.6 / 20.2 m | measured | [1], Dinosaur trees |
| Height by age: under 30, 30 to 60, 60 to 110, 110 to 150, 150 to 250 years (medians) | 10.8, 13.0, 16.0, 16.5, 17.1 m | measured | [1] |
| Trunk by the same ages (medians) | 27, 41, 81, 74, 108 cm | measured | [1] |
| Trunk over height, trunk over 60 cm, 10 / 50 / 90% | .041 / .056 / .079 | measured | [1] |
| Trunk over height by trunk class: under 12.7, 12.7 to 20, 20 to 30, 30 to 45, 45 to 60, 60 to 80 cm | .011, .014, .016, .022, .023, .038 | measured | [2], n = 9, 59, 38, 33, 11, 10 |
| Height, FIA Utah, 10 / 50 / 90% | 11.0 (25%), 14.0, 21.7 m; largest 32.6 | measured | [2], n = 165; first figure is the lower quarter, 10% is 9.1 |
| Largest | 25 m, trunk 2 m; elsewhere 12 to 35 m, 0.3 to 1.5 m | measured | [3], [4] |
| Crown radius in forest | 0.149 h^1.10 m (narrowleaf's equation) | derived | docs/research/crown-allometry.md |
| Crown width over height, open grown | 0.78 or more (Zion Lodge, top cut off), 1.09 (desert wash) | derived | pixels in two photos [7] |
| Crown width over height, closed gallery | 0.55 | estimate | between the two rows above |
| Crown ratio, poles of 12.7 to 20 cm | 75% | measured | [2] |
| First heavy limbs | 0.15 and 0.40 of the height | derived | same two photos |
| Heavy limbs | 3 to 5 | estimate | photos |

## Old trees: dead limbs yes, broken tops rarely

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Live share of the crown, under 30 years, 10 / 50 / 90% | 85 / 95 / 100% | measured | [1] |
| the same, 60 to 110 years | 55 / 85 / 95% | measured | [1] |
| the same, 150 to 250 years | 60 / 77.5 / 90% | measured | [1] |
| Dry site (lower Green), 60 to 110 years | median 20% | measured | [1] |
| Broken top, live trees | 8 of 165; 0 of 26 over 45 cm | measured | [2] |
| Height kept by those 8 | .26 to .96, median .63 | measured | [2] |
| Standing dead over 12.7 cm | 14 of 170 (8%) | derived | [2] |
| Which limbs die, stubs | whole outer limbs, half of them snapped | estimate | photos |

## Stands

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Basal area, five Rio Grande stands | 13.2 to 28.9 m2/ha | measured | [5] |
| Mean trunk of those stands | 11.7 to 58.4 cm | measured | [5] |
| Stems at 11.7 cm and at 58.4 cm | 1,230 to 2,690 and 49 to 108 per ha | derived | basal area over the area of the mean stem, pairing unknown |
| FIA plots with median trunk over 60 cm, stems per ha | 11, 15, 15, 31, 45, 64 | measured | [2] |
| FIA plots with median trunk under 20 cm | 15 to 586 per ha | measured | [2] |
| Densest gallery plots (36 and 39 cm) | 238 and 223 per ha, 28.8 and 20.8 m2/ha | measured | [2] |
| Plots by median trunk: under 20, 20 to 45, over 45 cm | 9, 16, 6 of 31 (29 / 52 / 19%) | measured | [2] |
| Used: bar, pole, mature, old | 4,000 / 1,000 / 100 / 35 per ha | bar estimate, others inside the ranges above | |
| Mean spacing | 1.6 / 3.2 / 10 / 17 m | derived | 1 / sqrt(density) |
| Ground cover of an unbroken stand | .455 / .834 / .51 / .528 | derived | counted over the form, three seeds |
| Trunk size against distance from the river | related, form differs by site | measured | [5] |
| Cohort shares by distance (`cohort`) | bands at 20 and 60 m | estimate | their mean is held to the FIA shares |
| Seedlings per m2 | not found | | |

## Elevation split with narrowleaf cottonwood

FIA Utah, distinct plot places [2]:

| m | Fremont | narrowleaf |
|---|---|---|
| 1,200 to 1,500 | 8 | 1 |
| 1,500 to 1,700 | 5 | 0 |
| 1,700 to 1,900 | 3 | 2 |
| 1,900 to 2,100 | 1 | 3 |
| 2,100 to 2,300 | 3 | 16 |
| over 2,300 | 0 | 2 |

Native range 760 to 1,860 m (measured, [3]). `share`: 95% up to 1,500 m, even at 1,750 m, 5% from 2,000 m. The shape is derived. Even at 1,750 m instead of the statewide 1,850 to 1,900 is an estimate, for the northern end of the range. In FIA between 40 and 41.8 N the narrowleaf places lie at 1,829 to 2,256 m; the only Fremont is at 1,911 m. No FIA plot has either species on the Salt Lake valley floor.

## Leaf

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Blade length, width | 4 to 10 cm, 4.5 to 12.5 cm | measured | [3] |
| Blade length over width | 0.6 to 1.2 | measured | [3] |
| Stalk | half to all of the blade length, flattened | measured | [3], [4] |
| One leaf (photo): width over length, stalk over length | 1.21, 0.79 | derived | pixels [7] |
| Mean used | 7 cm long, 8 cm wide | derived | middle of the ranges |
| Leaf area index of stands, lower Colorado | 3.5 | measured | [6]; the crown's 4.0 is consistent with it |
| Light extinction | k = 1.25: leaves face the sun | measured | [6] |
| Reflectance R / G / B | .087 / .121 / .053 | measured | docs/research/measured-optics.md |
| Transmittance | .071 / .099 / .009 (plains cottonwood) | measured, other species | same |
| Flutter frequency and angle | not found | | |

## Bark

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Young | smooth, whitish to light green | measured (words) | [3], [8] |
| Old | thick, deeply furrowed, grey or brownish, flat-topped ridges | measured (words) | [3], [8] |
| Ridges across the visible half of a trunk | 15 to 18, so 30 to 36 around | derived | 4 photos [7]; engine has 38 |
| Light ridges over dark furrows in the photo | 3.5 to 6.5 times | derived | includes shadow and exposure |
| Red over green of the light ridges | 1.12 to 1.44 | derived | same; engine 1.27 |
| Reflectance | no spectrum found | | engine value kept |
| Young bark .24 / .235 / .19 | | estimate | |
| Furrow depth | not found | | engine up to 4 cm |

## Year

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Autumn turn at 1,300 m | day 285 (12 October) | derived | ADR 0130 (swarm/autumn): 273.9 - 14.0 per km from 2,100 m |
| Autumn colour | bright gold | measured (words) | [8] |
| Bloom | March to April (species) | measured | [4] |
| Leaf-out on the Wasatch Front | not found | | |

## What is right in the engine already

Trunk over height of old trees (.055 against .056), leaf colours, leaf area, ridge count, crown width and fork within the photos.

## Wiring

1. `lib.rs`: `pub mod forms { pub mod fremont_cottonwood; }` beside the collector's other forms.
2. `species.rs`, index 0: `height_m: (14.0, 20.5)`, `dbh_over_h: 0.056`, `blade_m: 0.07`, `blade_w: 1.15`, `blade_at: 0.25`. Smaller blades mean about 20% more leaves at the same leaf area. Judge the blade by eye: two sharper or larger outlines have lost blind reviews.
3. `species.rs`, new entry from `YOUNG` (`FREMONT_YOUNG`). `crown.rs::habit` goes by symbol: match it by name or give it its own arm, about `masses: (4, 6), mass_r: (0.42, 0.68), flat: 1.15, points: 2200` (estimate).
4. `place.rs`: `UNDER`'s `(FREMONT_COTTONWOOD, 120, (2.0, 8.0))` becomes `(FREMONT_YOUNG, 120, (2.0, 8.0))`, and a Fremont that takes the 0.62 cohort factor becomes `FREMONT_YOUNG`. This alone removes the shrunken veterans.
5. `place.rs`, riparian: `r < share(elevation)` picks Fremont from the two cottonwoods' joint weight (550 per mille), else narrowleaf. Use an integer elevation in metres.
6. Later: `cohort` per patch and `tree` per cell give even-aged stands. `Tree::limbs` marks the dead quarters; `crown.rs` can drop their leaves and keep the wood.

## Sources

1. Thaxton and Friedman 2024, USGS data release, [doi:10.5066/P136LUQB](https://doi.org/10.5066/P136LUQB), `cottonwood_characteristics_dlp_ilp_can.csv`. 152 randomly chosen trees; "Dinosaur" is the 100 on the Yampa and upper Green. Missing values (-999) removed.
2. FIA DataMart, Utah (`UT_TREE`, `UT_PLOT`), species 748 and 749, all survey years. A plot measured twice counts twice except in the elevation table.
3. [UVU Capitol Reef Field Station, Populus fremontii](https://www.uvu.edu/crfs/native-plants/populus-fremontii.html).
4. [USDA NRCS Plant Fact Sheet, POFR2](https://plants.sc.egov.usda.gov/DocumentLibrary/factsheet/pdf/fs_pofr2.pdf).
5. Rowland, Biagini and Evans 2000, [Western North American Naturalist 60(4)](https://scholarsarchive.byu.edu/wnan/vol60/iss4/4), abstract only; 1,803 trees.
6. Nagler et al. 2004, [abstract](https://opus.lib.uts.edu.au/citation/handle/10453/8879).
7. Photos in `$STW_DATA/refs/cottonwood` (Wikimedia Commons, `sources.jsonl`).
8. [USU Extension, Fremont cottonwood](https://extension.usu.edu/treebrowser/catalog/cottonwood-fremont).

FEIS, Flora of North America, Gazal et al. 2006 and the USGS vegetation pages refused automatic reading and are not used.
