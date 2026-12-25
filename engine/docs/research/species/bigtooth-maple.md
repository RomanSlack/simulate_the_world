# Bigtooth maple (*Acer grandidentatum*, ACGR3) in the Wasatch

Written 2026-12-24 (sp-bigtooth-maple). Form in code: `layers/trees-broadleaf/src/forms/bigtooth_maple.rs`. **measured**: the source gives it. **derived**: the sum is shown. **estimate**: judgement.

FIA means our own run over the Utah tables, live trees in twelve Wasatch counties, 291 plots with maple, 174 of them with more than half of the stems maple ("maple stands"): `layers/trees-broadleaf/tools/fia_maple.py`. FIA treats this maple as a woodland species: one record is one root collar with all its trunks, and its diameter is the collar's, all trunks as one of the same cross section.

## Form

| Quantity | Value | Status | Source |
|---|---|---|---|
| Height of the canopy in maple stands (mean of the 5 tallest), 10 / 50 / 90% | 4.0 / 7.7 / 10.9 m | measured | FIA |
| The same on dry slopes / moist slopes and coves / narrow stream bottoms (59, 37, 3 plots) | 7.4 / 8.2 / 12.4 m | measured | FIA |
| Largest | about 15 m in canyon bottoms, 8 m as a shrub on dry slopes | measured | [FEIS][feis] |
| Height of every stem over 2.5 cm, 10 / 50 / 90% | 1.8 / 3.4 / 6.7 m | measured | FIA |
| The same over the canopy's height, 10 / 25 / 50 / 75 / 90% | .27 / .36 / .52 / .74 / .93 | measured | FIA, 139 plots with 10 or more maples |
| Stems over 2.5 cm per ha of ground, 10 / 50 / 90% | 345 / 2,138 / 4,757 | measured | FIA |
| Canopy cover of maple stands, 10 / 50 / 90% | 27 / 59 / 85% | measured | FIA |
| Stems per ha of canopy | 3,900 | derived | FIA, median over plots of stems over cover |
| Layered stems, one central Utah canyon | 1,680 per acre (4,150 per ha) | measured | [FEIS][feis] |
| Trunks per collar, stems over 12.7 cm: 1 / 2 / 3 / 4 / 5 or more | 57 / 19 / 8 / 5 / 11%, largest 24 | measured | FIA, 2,063 trees |
| The same under 12.7 cm: 1 / 2 or more | 94.5 / 5.5% | measured | FIA |
| Collar diameter over height: one trunk / several | .018 / .026 | measured | FIA, medians |
| Crown radius | 0.254 h, 10 to 90% x0.66 to x1.53 | derived | [crown-allometry.md](../crown-allometry.md) (Forest Vegetation Simulator equation) |
| Crown width over height, one entry for all | 0.56 | derived | 2 x 0.254 x 1.10 (root mean square of the spread, keeps the crown area) |
| Crown base over height, trees 3 to 5 / 5 to 8 / 8 to 12 / 12 to 20 m | .10 / .25 / .35 / .50 | measured | FIA, 1 minus the median uncompacted crown ratio |
| Leaf area over trunk section | 2,160 +- 199 cm2 per cm2 | measured | [von Allmen et al. 2015][allmen], Red Butte Canyon |
| Leaf area index under the canopy | 3.9 (10 to 90%: 1.5 to 7.7) | derived | FIA basal area x 2,160 / cover, median over plots. The engine's 4.0 stands |
| Clone outline | 1 to 6 overlapping discs of 1.8 to 4 m, mean 60 m2 | **estimate** | layering reaches about one crown radius per generation; no measured clone size found |
| Trunk lean | 8 to 25 deg with several trunks, up to 12 alone | **estimate** | by eye |

## Leaf and bark

| Quantity | Value | Status | Source |
|---|---|---|---|
| Blade length and width | 5 to 9 cm ([VT][vt]); 2.5 to 10 cm wide ([FEIS][feis]); 5 to 12.7 cm ([USU][usu]); 4 to 12 x 4 to 14 cm ([TSO][tso]) | measured | as named |
| Blade in the entry | 7.5 cm, width over length 1.07 | derived | mean of the ranges' middles; the outline's own ratio |
| Lobes | 3, sometimes 5, blunt, with a few blunt teeth | measured | VT, USU range plants |
| Sinus depth | reaches 0.39 of the way from tip to stalk | estimate | one Zion photo (`refs/autumn/Bigtooth_Maple_6212630696_.jpg`), seen at an angle |
| Petiole | 2.5 to 5 cm | measured | USU, TSO |
| Arrangement | opposite, each pair across the last | measured (opposite) | VT, USU range plants; crossed pairs are the genus' habit, estimate here |
| Green leaf, reflectance | .069 / .098 / .035, less .02 gloss in the entry: .049 / .078 / .015 | measured | sugar maple, [measured-optics.md](../measured-optics.md) |
| Green leaf, transmittance | .088 / .116 / .000 | measured | the same |
| Underside | .130 / .165 / .095 (paler, hairy) | estimate | no spectrum found |
| Bark | .179 / .156 / .111 | measured | maple bark with lichen, 2 samples, measured-optics.md |
| Bark relief | thin, smooth, shallow furrows with age ([VT][vt]); smooth or flaky (FEIS); shallow furrows, greyish flat ridges ([USU range plants][rp]) | measured | entry's furrow .25 is an estimate |
| Canopy from above, summer | .0417 / .0440 / .0236 | measured | autumn lane's fit to HLS v2.0, 30 m (proposed ADR 0130); mapped community, not checked trees |

## Where

| Quantity | Value | Status | Source |
|---|---|---|---|
| Elevation of plots with maple, 5 / 50 / 95% | 1,650 / 2,040 / 2,390 m | measured | FIA |
| Utah range | 1,280 to 2,800 m | measured | [FEIS][feis] (4,200 to 9,200 ft) |
| Share of all plots between 1,650 and 2,400 m that are maple stands: N to E / E to S / S to SW / SW to N | 16 / 10 / 1 / 13% | derived | FIA, aspect in eighths |
| Site class of maple stands (given for 138, 4 in other classes) | dry slopes 59, moist slopes and coves 37, rolling uplands 35, narrow stream bottoms 3 | measured | FIA |

**Not only a drainage tree.** The stream bottoms hold the tallest maples, but nearly all maple stands stand on slopes, and only the slopes between south and southwest lack them.

## Season

| Quantity | Value | Status | Source |
|---|---|---|---|
| Leaves full grown | 1 June, near Logan | measured | [FEIS][feis] |
| Turning | 25 September near Logan (FEIS); day 268.6 at 2,100 m, 9 days earlier per km up (autumn lane, 8,930 pixels) | measured | two sources that agree |
| Leaves fallen | 3 October near Logan; 0 to 38 days after turning in the satellite fit | measured | FEIS; autumn lane |
| Colour | yellow, orange, red; orange-red to red in Logan Canyon | measured | USU range plants, [USU][usu] |
| Order of turning | thicket decides three quarters, stem one quarter | estimate | stems layered from one plant are one clone |
| Brown leaves held into winter | **not supported** | not found | FEIS has them fallen by 3 October; the only mention is a photo caption on a gardeners' blog |

## Against the engine's entry of today

| Field | Engine | Here | Effect |
|---|---|---|---|
| `crown_w_over_h` | .72 | .56 | crowns 29% too wide, 65% too much area each |
| `leaf_refl` | .068 / .098 / .035 | .049 / .078 / .015 | the .02 of gloss is counted twice: the entry holds the raw measurement and the shader adds its own |
| `blade_m`, `blade_w` | .09, 1.0 | .075, 1.07 | leaves a fifth too long. The same leaf area then needs 1.35 times as many leaves |
| `height_m` | 4.5 to 9.5 | 4.5 to 10.5 | mean 7.5 m, measured 7.7 |
| `dbh_over_h` | .026 | .022 | .026 holds for several trunks, .018 for one; mean by their shares |
| `bark`, `furrow` | .17 / .15 / .125, .4 | .179 / .156 / .111, .25 | slightly warmer, smoother |
| trunks | 1 to 4, evenly | 57% one, tail to 12 | `trunks()` |
| grouping | single trees at 6% cover | thickets, 90% cover inside at 7.7 m | `thicket()`: this is the largest visible gap |
| leaves on the shoot | golden angle (`crown.rs`) | opposite pairs | `leaf_azimuth()`, seen only within a few metres |

## Wiring

1. `lib.rs`: `pub mod forms { pub mod bigtooth_maple; }`
2. `species.rs`, `SPECIES[7]`: replace the literal by `crate::forms::bigtooth_maple::BIGTOOTH_MAPLE` (the id constant of the same name stays).
3. Placement (`place.rs`): per genet cell `thicket(genet, top_m)`, `genet` hashed from the cell's integer address, `top_m` from the lidar canopy height or `top_height_m(genet)`. Each `Ramet` becomes a `Tree`: base at `at_mm`, `height_m`, look seed from `seed`. Crown width differs per ramet (`crown_r_m`): scale the archetype across by `crown_r_m / (0.28 height_m)`.
4. Share of the ground to put under thickets: cover wanted over `far_cover(top_m)`. Measured stands: .59 / .90 = 65%. A mean thicket is `FAR_AREA_M2`. `shrubs` already fills this community with brush, so one of the two must give way there (`MAPLE_COVER`).
5. `crown.rs`: `trunks()` for the stem set in place of the even 1 to 4; for ACGR3 the shoot's `j * 2.4` becomes `leaf_azimuth(j / 2, j, phase)`, both leaves of a pair at one `t`.
6. Autumn: `Ramet::turn / 65536` is the `plant` number of `autumn_leaf`.
7. Near blade outline: `BLADE` (half outline), if the aspen lane's `leaf_outline.slang` wants a drawn shape with sinuses.

Test on the pod: `species.rs` names `stw_ecology`, so a small root file includes both modules with `#[path]` and links a one-function stub of that crate; or, once step 1 is in, `cargo test -p stw-trees-broadleaf forms::bigtooth_maple`.

Not found: clone size, trunk lean, leaf angle, internode length, underside spectrum, red leaf spectrum, density of stems under 2.5 cm by height.

[feis]: https://research.fs.usda.gov/feis/species-reviews/acegra
[vt]: https://dendro.cnre.vt.edu/dendrology/syllabus/factsheet.cfm?ID=587
[usu]: https://extension.usu.edu/forestry/tree-identification/maples/canyon-maple
[rp]: https://extension.usu.edu/rangeplants/shrubs-and-trees/bigtooth-maple
[tso]: http://www.treesandshrubsonline.org/articles/acer/acer-grandidentatum/
[allmen]: https://sperry.biology.utah.edu/publications/von%20Allmen%202015%20Trees.pdf
