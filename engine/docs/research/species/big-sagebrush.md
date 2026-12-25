# Big sagebrush (Artemisia tridentata), three subspecies

Agent `sp-big-sagebrush`, 2026-12-25. Code: `layers/shrubs/src/forms/big_sagebrush.rs`. For the lanes `sage` (near plants), `valley-floor` (`materials/src/steppe.rs`) and the collector `col-shrubs`. **m** measured (the source gives it), **d** derived (sum shown), **e** estimate (my judgement).

## Table

| | Wyoming (ssp. wyomingensis) | basin (ssp. tridentata) | mountain (ssp. vaseyana) | unit | kind, source |
|---|---|---|---|---|---|
| Height, Utah winter range, median of site means (10 to 90%) | 0.53 (0.36 to 0.70), 29 sites | 0.83 (0.73 to 1.01), 13 sites | 0.60 (0.46 to 0.80), 118 sites | m | m [1] |
| Height, five Utah sites, stalks not counted | | | 0.53 to 0.67 (site means) | m | m [2] |
| Height elsewhere | 0.45 to 1.00 [3], under 0.9 [4] | 1.2 to 1.8, some over 2.4 [3]; 1 to 3 [5] | about 0.9 [4] | m | m [3 4 5] |
| **Height in the code** (least, median, most) | 0.28, 0.50, 0.90 | 0.80, 1.50, 3.00 | 0.33, 0.62, 1.20 | m | median of the outer two m; basin d (below) |
| Crown diameter, Utah winter range, median of site means (10 to 90%) | 0.72 (0.51 to 0.99) | 0.97 (0.82 to 1.07) | 0.83 (0.62 to 1.04) | m | m [1] |
| Crown area, five Utah sites | | | 0.54 to 1.01 (0.83 to 1.13 m across) | m2 | m [2], diameter d |
| Crown diameter over height | 1.40 | 1.19 | 1.39 [1], 1.67 [2] | | d |
| Crown diameter against height | h^0.80 | h^0.66 at 0.7 to 1.2 m | h^0.78 | | d, fit to the site means of [1] |
| Crown at the median height in the code | 0.71 | 1.55 | 0.90 | m | m, basin e |
| Main stems at the ground | 2 to 3 twisted portions [3] | one trunk [3 4] | branching at or just above the ground [4]; 2 to 4 (e) | | m, mountain count e |
| Basal stem diameter | 0.085 h (e, as mountain) | 0.060 h (e, photographs) | 4.3 to 5.3 cm at 0.57 m, 0.085 h | | mountain m [2] |
| Form | U, branches from the base | Y, one stem, tree-like | U, basal branching | | m [6] |
| Crown top | uneven | uneven | even, flat | | m [3 4 6] |
| Lowest foliage | often at the ground [7]; 0.10 h (e) | as much as 0.6 to 1.0 m or more up [5]; 0.30 h (e) | often at the ground [7]; 0.10 h (e) | | |
| Persistent leaf, length | 8.3 +- 2.8 | 17.3 +- 3.1 | 12.0 +- 4.4 | mm | m [3] Table 1 |
| Persistent leaf, width | 2.7 +- 0.8 | 3.1 +- 0.7 | 3.0 +- 1.1 | mm | m [3] Table 1 |
| Length over width | 3.1 | 5.6 | 4.0 | | m [3] |
| Leaf margins | curved outward, bell | straight, widest at the tip | widest just below the lobes | | m [3 6] |
| Leaf thickness | 0.55 to 0.72 | not found | 0.55 to 0.72 | mm | m [7], mix of the two |
| Leafy shoot | 4.7 +- 2.4 | 11.2 +- 6.4 | 6.9 +- 2.0 | cm | m [3] |
| Flower stalk | 10.4 +- 4.2 | 20.1 +- 8.5 | 21.4 +- 6.0 | cm | m [3] |
| Stalks rise from | all through the crown | all through the crown | the top only, above the foliage | | m [3 4] |
| Heads per 10 cm of stalk; head width | 82 +- 41; 1.1 mm | 150 +- 74; 1.2 mm | 80 +- 47; 1.2 mm | | m [3] |
| Stalks per m2 of crown | 120 | 120 | 120 | | e, photographs `refs/sage/bark0` and `bark5` |
| Flowering begins | August | late August | July | | m [6] |
| Crown cover, undisturbed | 8 to 11% least disturbed, rarely over 25% | not found; 15% (e) | 25 to 40% common in the Uintas after 30 years without fire | | m [5] |
| Line-intercept cover, Utah range, median (10 to 90%) | not separated by my parse | 10 (2 to 17), 10 sites | 10 (2 to 25), 91 sites | % | m [1], browsed and partly burnt |
| **Cover in the code** | 0.12 | 0.15 | 0.24 | | e inside those ranges |
| Plants, Utah range, median of site means | 0.80 | 0.31 | 0.41 | per m2 | m [1], all ages but seedlings |
| Mature plants in the code, cover over mean crown area | 0.12 / 0.436 = 0.28 | 0.15 / 2.14 = 0.070 | 0.24 / 0.695 = 0.35 | per m2 | d |
| Spacing | more even than chance: neighbourhood grows with plant size, crowding shrinks it [8]; the strength (Clark-Evans 1.1 to 1.25) is e | same | same | | direction m, strength e |
| Dead share of twigs under 6 mm | 0.07 under 25 cm of height, 0.17 at 25 to 34, 0.35 at 35 to 79, 0.48 above | not found | same | | m [7] Table 3, the two together |
| Dead share of the crown | | | 0.15 to 0.19 | | m [2] |
| Soil depth | 25 to 75 | 90 and more | 45 to 90 and more | cm | m [4] |
| Height above sea level | 800 to 2,200 | 600 to 2,100 | 800 to 3,100 | m | m [4], whole range |
| Precipitation | 200 to 300 | 200 to 400 and more | over 350 | mm | m [4] |

**Leaf drop (all three).** Utah plants shed 60 to 65% of their leaf area between June and August (**m** [9], Wyoming and mountain). About a third of the leaf weight stays through the winter (**m** [10], abstract read). The large spring leaves fall; the small ones carry over.

**Basin height.** The 13 sites of [1] are browsed upland winter range (0.83 m). On deep valley soil, which is where the engine needs it, [3] gives 1.2 to 1.8 m, [5] 1 to 3 m, [9] "generally over 1.5 m". The code takes 1.50 m (**d**). Its crown there: 0.954 x (1.5 / 0.825)^0.66 to ^0.85 = 1.42 to 1.59 m (**d**, extended beyond the measured heights), 1.55 used.

**A source that contradicts itself.** Brown [7] Table 2 gives ln A = -10.19 + 1.917 ln H (A in m2, H in cm), so 0.10 m2 at 60 cm. That is seven times less than [2] measured, and his Table 4 loadings do not follow from it. Only the slope is used, as a check: area with H^1.92, so diameter with H^0.96. The Wyoming to mountain ratio of his fits, 0.98 at 60 cm, agrees with [1].

## Which one stands where

- Our own SSURGO table (`layers/ecology/data/ecosites.csv`, **m**): in BpS 11260, sagebrush steppe, 470 km2 of ecological sites name a big sagebrush: **Bonneville 87%, Wyoming 10%, mountain 3%**. In 11261: Bonneville 54%, mountain 45%. In 10804: Bonneville 60%, Wyoming 36%. Basin is 0.2 km2 of all (0.02%); much of its deep soil became farmland [5], so today's soil survey undercounts it on a valley floor without farms.
- "Bonneville" is the undescribed form of the lake's terraces: **growth form of the Wyoming, leaves of the mountain subspecies** (**m** [4]). So the benches below the canyons carry low, uneven, U-shaped plants with 12 mm leaves. The code has it as `BONNEVILLE`.
- Height alone does not part Wyoming and mountain in Utah: in [1] both stand from about 1,620 to 2,080 m (10 to 90% of the sites). Soil depth and moisture do. In Utah they mix at 30 to 36 cm of precipitation, about the pinyon-juniper belt (**m** [5]).
- Basin follows deep, well-drained alluvium: canyon bottoms, old terraces, drainages; not wet meadows (**m** [5]).
- `shares(height, soil depth, wetness)` puts this in integers. Its ramps (mountain centred on 1,600 m, plus 200 m on thin soil, 100 m lower in hollows) are **e**.

## Colour (linear Rec.709)

| | value | source |
|---|---|---|
| Leaf | 0.288 / 0.307 / 0.228 | m, `measured-optics.md` `leaf_sagebrush`, n 34 |
| Grey dead wood | 0.157 / 0.127 / 0.098 | m, `twigs_dead`, n 7, shrubs in general |
| Dead leaf, stalk | 0.227 / 0.157 / 0.096 | stands in: `litter_broadleaf`, n 2; none measured for sagebrush |
| Whole crown from above, June to September | **0.094 / 0.078 / 0.049** | m, `canopy_sagebrush_utah`, Rush Valley, n 190 |

Leaves alone cannot give the measured crown: they are 28% greener against red and 52% bluer. A view of 23% leaf, 36% grey wood and 41% dead leaf and stalk does, with 70% of the scattered light meeting the crown again and 0.37 for its own shade: 0.094 / 0.077 / 0.052 (**d**; the three shares and the two factors are fitted to three channels, so this shows the measurement is explainable, not that the shares are right). The same mix at full leaf (50%) gives 0.107 / 0.099 / 0.068 in early June.

## What the engine draws now, worst first

Read in `origin/swarm/sage` b20395e0 and the base 40c8a450. No render made.

1. **Too large and too few.** Crowns are 0.47 to 1.23 m tall, mean 0.85, and 1.36 m across. Measured medians here are 0.50 to 0.62 and 0.71 to 0.90 m, so each bush covers 2 to 3.5 times the ground it should. One crown per 2 m cell cannot make up for it: at the measured size 0.28 to 0.35 plants per m2 are needed and the lattice holds 0.25. `stand()` puts up to four in a cell.
2. **Leaves stay all year.** `season()` keeps 75% from September to March. Measured: about 38% by late August, about a third in winter. The autumn and winter plant is thin, grey wood shows, stalks dominate.
3. **Leaves too long and too wide** for the plants of the benches: 11 to 23 mm by a quarter of that; measured 8.3 x 2.7 (Wyoming) and 12.0 x 3.0 mm (Bonneville, mountain). Growing one 0.90 m plant and scaling it also scales its leaves.
4. **One shape for three.** No flat-topped plant with stalks only above it, no tree-like one with a clear trunk.
5. `SAGE_RGB` 0.12 / 0.12 / 0.087 is a placeholder: 28%, 54% and 78% above the measured crown.
6. Stalks 0.10 to 0.30 m: right for basin and mountain, twice too long for Wyoming (0.104 +- 0.042).

## Wiring

`layers/shrubs/src/lib.rs` (mirror in `shrubs.slang`; the test `shader_constants_match` holds them together):

```rust
pub mod forms { pub mod big_sagebrush; }
pub const SAGE_RGB: [f32; 3] = forms::big_sagebrush::CROWN_RGB; // was [0.12, 0.12, 0.087]
pub const SAGE_H_M: f32 = 0.55;                                 // was 0.85
// Crown::of, sage branch: r = h * 0.72 on average; was h * 0.80
return Crown { h, r: h * (0.47 + 0.25 * vary), tint: [lum; 3], sage: true };
```

With these two alone the cover falls from 0.16 to about 0.05, so they need `stand()` in the same step. Far crowns: one crown per cell of the summed area, radius `(n as f32).sqrt() * r`.

`layers/shrubs/src/steppe.rs` (`swarm/sage`):

```rust
use crate::forms::big_sagebrush as sage;
s[0] = [sage::leaves_left(day), 0.0, 0.0, 0.0];                 // season()
let [out, dry] = sage::stalk_state(&sage::WYOMING, day);        // per subspecies once grown apart
// place(): `soil_cm` and `wet` from the community field; hh is ellipsoidal: some 15 to 20 m less than the height above sea level (e)
let s = sage::which(hh as i32, soil_cm, wet, drift_hash, hs[1], hh < 1590.0);
let (n, at) = sage::stand(c, seed, s);                          // offsets east, north in metres
let p = sage::plant(c, k, seed, s);                             // p.h, p.r, p.axes, p.az, p.stems
```

`layers/shrubs/src/grow.rs`: three `Heads` in place of one (starting values from the table, not rendered):

| field | Wyoming, Bonneville | basin | mountain |
|---|---|---|---|
| h, r | 0.50, 0.355 | 1.50, 0.775 | 0.62, 0.45 |
| trunks, trunk_r | [2, 3], 0.021 | [1, 1], 0.045 | [2, 4], 0.026 |
| z_lo, dome, skirt | 0.10, 0.50, 0.7 | 0.35, 0.36, 0.0 | 0.10, 0.16, 0.6 |
| dead | 0.15 | 0.18 | 0.15 |
| `Foliage` len, wid | [0.0055, 0.012], 0.33 (Bonneville [0.008, 0.017], 0.25) | [0.0125, 0.023], 0.18 | [0.008, 0.017], 0.25 |
| spike length, where | 0.06 to 0.15, all shoots | 0.11 to 0.29, all shoots | 0.15 to 0.28, only `u.z > 0.5` |

Smaller leaves need more of them for the same leaf area (Wyoming about three times today's `per_m`); if memory forbids it, keep the count and accept a thinner plant before widening the leaf. `on_leaf()` gives the cut leaf shape per subspecies.

`materials/src/steppe.rs` (valley-floor): 0.30 to 1.0 m tall is inside the table for the terraces. Far mean colour `CROWN_RGB`; `crown_rgb(leaves_left(day))` follows the year.

## Not found

Leaf size of the spring leaves, stalks per plant, stem counts of the mountain subspecies, crown base heights as numbers, a measured nearest-neighbour index, cover of basin stands, reflectance of dead sagebrush leaves and stalks, transmittance.

## Sources (all opened, except where said)

1. Utah Division of Wildlife Resources, range trend reports 2006 (Northern), 2007 and 2012 (Central), Browse Characteristics tables, for example [2012 Central](https://wildlife.utah.gov/pdf/range-trends/2012_Central_Region_Vol_1_Range_Trend_Report.pdf). Downloaded and parsed by `sp-rabbitbrush-bitterbrush`; I checked rows against the text and split them by subspecies. Height and crown are of mature plants nearest to fixed marks, up to 50 per site. The splits use all units in the files, not only the Wasatch and Oquirrh ones.
2. Landeen, Kitchen, Allphin, Petersen 2019, five Utah mountain big sagebrush sites 15 to 26 years after fire, Rangeland Ecol. Manage. 72:515, Table 2, [treesearch 58609](https://research.fs.usda.gov/treesearch/58609).
3. Winward and Tisdale 1977, Taxonomy of the Artemisia tridentata complex in Idaho, Univ. Idaho Bull. 19, [fwres152](https://objects.lib.uidaho.edu/fwres/fwres152.pdf). Table 1 read from the page image, its text layer is garbled.
4. USDA NRCS Plant Guide, Big sagebrush, [pg_artrs2](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_artrs2.pdf).
5. Goodrich 2005, Classification and capabilities of woody sagebrush communities, RMRS-P-38, [treesearch 21435](https://research.fs.usda.gov/download/treesearch/21435.pdf). The 8 to 11% is Winward 1991 as cited there.
6. Rosentreter 2005, Sagebrush identification, ecology, and palatability, RMRS-P-38, [BLM copy](https://www.ntc.blm.gov/krc/system/files/legacy/uploads/3576/Sagebrush%20Identification%20Ecology%20and%20Palatability%20Relative%20to%20Sage%20Grouse..pdf), Table 4 and key.
7. Brown 1982, Fuel and fire behavior prediction in big sagebrush, INT-RP-290, [treesearch 50071](https://research.fs.usda.gov/treesearch/50071).
8. Spatial patterning of Artemisia tridentata neighborhoods, dataset page and abstract only, [Dryad sxksn033t](https://datadryad.org/dataset/doi:10.5061/dryad.sxksn033t).
9. Kolb and Sperry 1999, Differences in drought adaptation between subspecies of sagebrush, Ecology 80, [PDF](https://sperry.biology.utah.edu/publications/Kolb_Sperry%201999.pdf).
10. Miller and Shultz 1987, Great Basin Nat. 47(2), abstract only, [BYU](https://scholarsarchive.byu.edu/gbn/vol47/iss2/6).

FEIS and the Flora of North America refused automated reading, so neither is used.
