# Rubber rabbitbrush and antelope bitterbrush

*Ericameria nauseosa* (ERNA10, older name *Chrysothamnus nauseosus*) and *Purshia tridentata* (PUTR2) on the benches, disturbed ground and foothills of the Wasatch Front. Code: `layers/shrubs/src/forms/rabbitbrush_bitterbrush.rs`. **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (judgement).

## Sources

- **DWR**: Utah Division of Wildlife Resources range trend reports, [2006 Northern](https://wildlife.utah.gov/pdf/range-trends/2006_Northern_Region_Range_Trends_Report.pdf), [2007 Central 1](https://wildlife.utah.gov/pdf/range-trends/2007_Central_Region_Vol_1_Range_Trends_Report.pdf), [2012 Central 1](https://wildlife.utah.gov/pdf/range-trends/2012_Central_Region_Vol_1_Range_Trend_Report.pdf), and the [method](https://wildlife.utah.gov/pdf/range-trends/range-trend-methods.pdf). Used here: management units 3, 4, 5, 6, 7, 17, 18A, 18B (Ogden to Provo, Kamas, Oquirrh and Stansbury). Their tables "Browse Characteristics" (plants per acre in five 1/100 acre strips; height and crown width of up to 50 mature plants) and "Canopy Cover, Line Intercept" were read by script and spot-checked by eye. Statistics of size are over plot means, so a plot read five times counts once.
- **USDA-R**, **USDA-B**: NRCS plant guides for [rabbitbrush](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_erna10.pdf) and [bitterbrush](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_putr2.pdf).
- **UVU-R**, **UVU-B**: Utah Valley University, [rabbitbrush](https://www.uvu.edu/crfs/native-plants/ericameria-nauseosa-speciosa.html) and [bitterbrush](https://www.uvu.edu/crfs/native-plants/purshia-tridentata.html). **USU**: [Utah State University range plants](https://extension.usu.edu/rangeplants/shrubs-and-trees/gray-rabbitbrush).
- **ECO**: this repo's `layers/ecology/data/composition.csv` (soil survey ecological sites, BLM AIM plots). **OPT**: `docs/research/measured-optics.md`.
- **PH**: reference photos `$STW_DATA/refs/sage/rabbit0` to `rabbit7` (Wikimedia Commons).
- Not read: FEIS, Flora of North America and Jepson refuse automated reading. Their numbers are not used here.

**Bias of DWR.** The plots are deer and elk winter range, chosen for their browse. Bitterbrush is likely over-represented and is hedged low; roadsides and town lots, where rabbitbrush is common, are absent. Only 5 of the 85 plots with a known elevation lie below 1,585 m, so the valley floor is hardly covered.

## Size and shape

| quantity | rabbitbrush | bitterbrush | kind, source |
|---|---|---|---|
| plots with sizes | 45 | 54 | M, DWR |
| height, m: 10%, median, mean, 90%, largest | 0.46, 0.62, 0.65, 0.85, 1.27 | 0.28, 0.53, 0.63, 1.04, 1.93 | M, DWR |
| crown width, m: same | 0.53, 0.86, 0.87, 1.37, 1.75 | 0.70, 1.16, 1.26, 1.96, 2.90 | M, DWR |
| width over height | 0.87 / 0.65 = 1.34 | 1.26 / 0.63 = 2.0 | D |
| rank correlation of height and width | 0.74 | 0.60 | M, DWR |
| (big sagebrush, 81 plots, for scale) | height 0.60, width 0.86 median | | M, DWR |
| height, species at large, m | 0.3 to 2.4 (USDA-R), 0.3 to 2.0 (UVU-R) | 0.6 to 1.8, width to 2.4 (USDA-B); to 2 (UVU-B) | M |
| growth form | rounded crown, stems from the base, erect and spreading | from erect to decumbent; low branches root where they touch soil | M, USDA |
| stems from the ground | 45 | 6 | E |
| lowest foliage, share of height | 0.33 (bare grey stems below, PH) | 0.05 | E |
| leaf length and width, mm | 19 to 70 by 0.5 to 3 (USDA-R); 6 to 70 by 0.5 to 1.5 (UVU-R) | 4 to 20 by 2 to 12, wedge, greyish below (UVU-B); three lobes at the tip (USDA-B) | M |
| yearly shoot, cm: 10%, median, 90% | not found | 3.8, 6.5, 10.9 (78 readings) | M, DWR |
| flower | tube 6 to 10 mm (USDA-R), heads 6.5 to 8.6 mm in rounded clusters at the tips (UVU-R) | petals 5 to 9 mm, pale yellow to yellow or white (UVU-B) | M |
| leaf area index of a crown | 1.2 | 2.0 | E, not found |
| life span | 5 to 20 years, mature in 2 to 4 (USDA-R) | long-lived (USDA-B) | M |

## Where and how much

| quantity | rabbitbrush | bitterbrush | sagebrush | kind, source |
|---|---|---|---|---|
| share of the three by plant count (86 plots since 1992) | 3.1% | 9.0% | 87.9% | M, DWR |
| share by crown area | 2.3% | 19.1% | 78.6% | D, count times pi/4 width squared |
| share by line intercept (79 plots, last reading) | 2.0% | 26.2% | 71.8% | M, DWR |
| mean cover over all plots | 0.26% | 3.3% | 9.1% | M, DWR |
| cover where present: median, 90% | 0.3, 2.4% | 2.6, 25% | 7.7, 24% | M, DWR |
| plants per m2 where present: median, 90% | 0.01, 0.13 | 0.06, 0.25 | 0.33, 1.06 | M, DWR |
| densest stand found | 0.74 per m2 in 1997, a chained and gullied fan (plot 16C-8, outside the units above) | 0.53 | 2.7 | M, DWR |
| elevation in Utah, m | 1310 to 2290 (UVU-R) | 1220 to 2775 (UVU-B) | | M |
| share of count, plots 1585 to 1707, 1707 to 1829, 1829 to 2012, above 2012 m | 3.4, 6.1, 3.0, 0.1% | 12.6, 5.0, 13.2, 10.8% | | M, DWR |

**They do not mix evenly.** The 85 plots that hold any of the three fall into three kinds of ground:

| ground | plots | rabbitbrush | bitterbrush | sagebrush | plants per m2 |
|---|---|---|---|---|---|
| rabbitbrush at least 23% (at least three of them burnt: 17-14, 17-26, 04-3) | 9, all below 2,010 m (of 66 there: 14%) | 38.9% | 11.9% | 49.2% | 0.19 |
| bitterbrush over 20% | 16 (19%) | 0.2% | 51.9% | 47.9% | 0.37 |
| the rest | 60 | 1.5% | 2.2% | 96.3% | 0.53 |

Rabbitbrush "may appear to dominate a plant community soon after disturbance" and is later replaced (USDA-R).

### Share of the shrub canopy without sagebrush (`ShrubKind::share`)

DWR line intercept, sagebrush, snakeweed, low rabbitbrush and Oregon grape left out:

| plots | oak | snowberry | bitterbrush | serviceberry | cliffrose | mountain mahogany | sumac | maple | rubber rabbitbrush |
|---|---|---|---|---|---|---|---|---|---|
| oak (11) | 56.8% | 17.8% | **14.5%** | 2.4% | 1.9% | 3.0% | 2.1% | 1.4% | **0.1%** |
| sagebrush (74) | 6.5% | 15.7% | **51.9%** | 8.2% | 9.1% | 2.4% | 0.0% | 0.1% | **4.5%** |

ECO, bitterbrush share of shrub production without sagebrush: oak 14.5 to 18%, maple 10 to 12%, mahogany 18 to 26%, riparian 9 to 11%, aspen 10 to 16%, sagebrush 24 to 37%. Rabbitbrush: 2% by production, 9 to 23% of cover in the statewide AIM plots. Taken (D): bitterbrush 0.145, 0.10, 0.20, 0.50, 0.09, 0.08 (other: E, between aspen and conifer); rabbitbrush 0.06 in sagebrush, 0.001 in oak, else 0.

## Colour (linear Rec.709) and calendar

| quantity | value | kind, source |
|---|---|---|
| rabbitbrush leaf | 0.155 / 0.165 / 0.095 | M, OPT, one sample |
| rabbitbrush twig, white felt | 0.42 / 0.41 / 0.37 | E. PH: lit twigs in rabbit0 are 0.88 of the flower's red and nearly neutral; in rabbit5 lit twigs are 3 to 4 times as bright as the leaves beside them |
| rabbitbrush foliage as drawn, leaf and twig | 0.242 / 0.246 / 0.186 | D, 0.67 leaf + 0.33 twig (the 0.33 is E) |
| rabbitbrush flower | 0.685 / 0.430 / 0.020 | E, from a yellow pansy petal, splib07: 0.685 / 0.419 / 0 (M). Photo G/R 0.75 |
| spent heads | 0.46 / 0.40 / 0.30 | E, the sage lane's value |
| bitterbrush leaf | 0.085 / 0.108 / 0.052 | E. No spectrum found. "Grey green to bright green" (USDA-B) |
| bitterbrush flower | 0.62 / 0.54 / 0.18 | E, the sage lane's value; pale yellow (UVU-B) |
| rabbitbrush bloom | from late July (cool montane) to October (USDA-R); drawn 13 August to 27 October | M; days E |
| spent heads | "often persist well into the next year" (USU) | M; share left by month E |
| bitterbrush bloom | April to June in Utah (UVU-B); drawn 2 May to 14 June at 1,700 m | M; days E |
| yellow share of the crown in bloom | 0.60 from above | E. PH rabbit0, side view: 0.43 of the upper crown, 0.24 of the whole plant |
| leaves in winter | bitterbrush keeps some (USDA-B) | M; rabbitbrush not found |

## What the engine draws now

Checked 2026-12-24. `shrubs` and `materials` on the swarm branch show neither plant: `SAGE_ON` is false, and the steppe in `materials` has sagebrush and bunchgrass only. The code that is off, and lane `sage` (`steppe.rs`, `grow.rs`), have these differences, biggest first:

1. **One steppe crown in four is rabbitbrush** (`hs[1] >> 30 == 0`). Measured: 3 in 100, and those stand together on disturbed ground.
2. **Bitterbrush is too tall and narrow**: `size_of` gives 1.15 h and 1.2 r of a sagebrush; plot medians give 0.88 and 1.35. The grown plant is 1.4 times as wide as tall; measured 2.0. Its shoots are 8 to 20 cm; measured 4 to 11.
3. **`SAGE_H_M` 0.85 m**; plot median 0.60 m.
4. **Rabbitbrush twigs** are yellow-green (0.270 / 0.290 / 0.195) in `steppe.slang`; the local subspecies is white-felted. Its leaves are 1.3 to 2.6 mm wide; measured 0.5 to 1.5.
5. **Heads vanish after October**; they should stay straw-coloured through winter.
6. The far tint of rabbitbrush against sagebrush (0.80, 0.93, 0.70) is too green. Foliage ratios here: 0.242 / 0.290, 0.246 / 0.310, 0.186 / 0.230 = 0.83, 0.79, 0.81.

## Wiring

For `col-shrubs`, in `src/forms/`: `mod rabbitbrush_bitterbrush;` and replace the `#[path]` lines by `use crate::kinds::*;`. Add `RABBITBRUSH` and `BITTERBRUSH` to `table::KINDS`. `accent` holds one colour, so the winter heads need either a second accent (`RABBIT_STRAW`, share 0.35 (E), days 300 to 365 and 1 to 100) or are left out.

For `sage` (`steppe.rs`), with `c` the lattice cell and `hh` its height in metres:

```rust
match plant(c, seed[0], hh.round() as i32, false) { None => return None, Some(p) => /* Kind */ }
let [h_mm, w_mm] = size_mm(p, c, seed[0]);   // instead of Crown::of and size_of
s[leaf::RABBIT_FLOWER as usize] = { let [open, spent] = heads(Plant::Rabbitbrush, day); [open + spent, (spent > open) as u32 as f32, 0.0, 0.0] };
```

`hh.round()` is a float: at an elevation limit two machines could disagree on a plant. Take the elevation from integer data if there is one. `None` thins disturbed ground (0.35 of the normal density) and bitterbrush ground (0.70).

## Tests

`rustc --test` on pod 3, seven tests, all pass. Over 80,000 cells at 1,750 m: rabbitbrush 3.4%, bitterbrush 10.5% of the plants; disturbed 13.6% and bitterbrush 18.7% of the ground. Over 40,000 plants each: rabbitbrush height 0.46, 0.62, 0.85 m and width 0.53, 0.86, 1.36 m (10%, median, 90%); bitterbrush 0.28, 0.53, 1.04 and 0.69, 1.16, 1.95. Mean crown area 0.697 and 1.510 m2 against the integrals 0.703 and 1.525. The size test was seen to fail on a wrong mean. Not rendered, and not built inside the crate.

Assumed, not measured: single plants spread as plot means do; a stretch of ground is 96 m wide.
