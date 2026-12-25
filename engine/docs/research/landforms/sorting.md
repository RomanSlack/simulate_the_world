# Stone size at the surface: one law for every landform (bind-sorting, 2026-12-25)

Code: `layers/terrain/src/landforms/sorting.rs`. A place answers `Stones { d50, sigma, cover }`: median b axis, spread of ln(size),
share of the ground under stones. `share(lo, hi)` gives a reader the cover of one size class. No hashes; at most two
powers and three exponentials per call, one logarithm per mixed part. **M** measured by the source, **D** derived here, **E** estimate.

## The law

| Ground | Median | Spread | Cover | Basis |
|---|---|---|---|---|
| Talus | top x (toe / top)^foot. Granite 0.105 to 0.72 m, quartzite 0.13 to 0.48, limestone and shale 0.065 to 0.23 | 0.70 | 0.94 | fit to [1] and to the Sundial (scout-talusfans) |
| foot | t^2 with t the share of the way down, or (0.70 - slope) / 0.45 | | | D; the slope form is form-taluscones' |
| Alluvial fan | 0.064 m x slope / 0.123 | 1.33 | 0.60 at the head to 0.16 at the toe | exponent M [2]; head size E, see below |
| Creek bed | 0.096 m x (area / 1 sq mile)^0.365 x slope^0.40, held in 23 to 207 mm | 0.69 | 0.95 E | fit to 33 reaches [3] |
| Till | 0.18 m, no trend | 0.88 | 0.45, old 0.20 | D from rock-till's counts; cover E |
| Lag (wind, wash) | what is left above 3 mm | narrower | 0.84 | D, tested on [2]; cover M, mean of three pavements [5] |
| Ordinary slope | 0.039 m | 1.53 | 0.023 + 0.162 ln(slope in %) | soil survey and Simanton and Toy 1994, as read by band-30-10cm |

**Fan head size.** Death Valley washes hold 0.160 m per unit slope, 3.3 times finer than used here. Wasatch upper fans are "pebble to cobble
gravel" (rock-alluvial-fan), and 64 mm is the border between the two; slope there is 7 degrees. No count for a Wasatch fan was found.
**Meeting ground.** `mix` averages ln(size) by weight; ordinary slope fills what the forms leave, with (1 - sum)^4 (E).

## Against the tables (law over measurement: bias, scatter, as factors)

Margins fixed beforehand: bias 1.3, scatter 1.5, because one of Denny's samples has an error of 0.5 phi, a factor of 1.41.

| Table | Points | Bias | Scatter | |
|---|---|---|---|---|
| Gray, igneous cones 1 and 2 | 10, 10 | 1.17, 0.86 | 1.29, 1.30 | fit |
| Gray, metasediment cones 1 and 2 | 10, 10 | 1.00, 1.00 | 1.14, 1.14 | fit |
| Sundial, by distance / by slope | 10 | 0.99 / 0.97 | 1.18 / 1.14 | fit |
| Sundial, ground under blocks over 0.3 m, ten tenths | 10 | largest miss 0.13 (0.39 against 0.52) | | not fitted |
| Shadow Mountain fan | 13 | 1.00 | 1.28 | fit |
| **Alkali Flat fan** | 7 | 0.78 | 1.47 | **not used in the fit** |
| **Bat Mountain fan** | 12 | 1.21 | 1.45 | **not used in the fit** |
| **Pavement beside the Shadow Mountain wash** | 13 | 0.95 | 1.33 | only the 3 mm cut chosen here; without the lag 0.60, 1.83 |
| Idaho creeks | 33 | 1.02 | 1.56 | fit; leaving one out 1.64; one size for all 1.80 |

The fan scale was refitted to the desert (one number, from Shadow Mountain) before the two fans were tested, so the test is of the trend and of
desert fans agreeing with each other, not of the Wasatch head size.

## What misses

- **Creeks.** The size a flood can just move (Lamb and others 2008, used by form-creeks) misses by 2.34 on these reaches, worse than one
  size for all, and is 1.9 times too coarse above 0.9 % slope, up to 6.8 times in creeks under 16 km2. Bankfull depth for that check came
  from a Wyoming curve [4], not from the reaches. The fit has only 10 reaches over 2 % and none in the Wasatch, and it carries no rock type.
- **Sorting is a trend.** Distance explains 22 to 37 % of the variance on Gray's cones, and the Cecret cone is not sorted.
- Gray gives a "mean b axis". Taken as the median; if it is an arithmetic mean, the medians are about 0.8 of it.
- Verdian 2021 has whole-fan medians of 0.25 to 0.58 m on granodiorite and 0.22 m on metasediment; the law gives about 0.20 and 0.10.
  So single walls differ by a factor of 2 to 3, by joint spacing. The wall's own block size would be the next input.
- A lognormal lag keeps about half of the parent's share under the cut. Harmless for drawing stones over 1 cm.
- Till: a power law (N over d as d^-3.6) has more giant blocks than a lognormal. Use rock-till's own `boulder` for those over 2 m.

## Agreement of the landform files (read and run 00:35 to 00:40, worktrees of the lanes)

| File | Today | Problem |
|---|---|---|
| taluscones.rs:49, scree.rs:63 | the same constants in both: quartzite 0.085 to 0.35 | agree with each other; 0.65 of the Sundial, scatter 1.56 |
| scree.rs:189 | size x (1 - bare) | bare ground makes stones smaller. It should lower the cover |
| chutes.rs:81, washes.rs:137 | 0.1 x run, 0.012 x floor | same fault: the mask scales the size, down to microns at its edge |
| creeks.rs:145 | Lamb's size | see above |
| moraines.rs:123 | 0.22 m x 0.7 to 1.4, stones over 14 cm only | within 1.3 of this law, fine |
| fans.rs:99, rivers, benches, cirques | 0 | between slope 0.21 and 0.20 the size falls from 0.35 m to nothing |
| all talus | `match s.ground` | ground under talus is mapped as colluvium, so a granite wall sheds quartzite sizes. `Site` has no supply rock |
| form-sum mod.rs `blend` | height only | **`d50` and `loose` reach no reader at all** |

## Agreement of the readers

| Reader | Today | Against the law |
|---|---|---|
| soil `soil_gen.slang:428` | `cov[6]`, one mix everywhere, median 12 mm (D from the numbers in the line) | ordinary slope 39 mm, fan head 64, till 180: 3 to 15 times too fine, no stone over 125 mm |
| boulders `talus.rs:162,163` | `APRON`, `TOE`, one pair for all walls | per class numbers below |
| boulders `scree.slang:114` | stones as large as 1 to 4 pixels, whatever is there | the smooth top of a fan gets the speckle of its foot |

Share of the ground per class of `talus.rs` (from 0.018 m, doubling), quartzite, and the cover each class needs once the coarser ones hide part of it:

| foot | d50 | cover needed, class 0 to 8 |
|---|---|---|
| 0 | 0.13 | 0.32 0.63 0.58 0.34 0.11 0.01 0 0 0 |
| 0.33 | 0.20 | 0.10 0.48 0.64 0.50 0.24 0.06 0.01 0 0 |
| 0.66 | 0.31 | 0.01 0.22 0.59 0.61 0.40 0.15 0.03 0 0 |
| 1 | 0.48 | 0 0.05 0.37 0.64 0.56 0.30 0.09 0.01 0 |

The same for `cov` of the soil at stony = 1, classes with upper ends 500, 250, 125, 62, 31, 16, 8, 4 mm (two classes are new):

| Ground | cov |
|---|---|
| ordinary slope | 0.06 0.11 0.17 0.21 0.21 0.18 0.12 0.06 |
| fan head | 0.09 0.16 0.23 0.27 0.24 0.17 0.08 0.03 |
| fan toe | 0.03 0.07 0.13 0.19 0.22 0.20 0.13 0.07 |
| till | 0.23 0.34 0.30 0.14 0.03 0 0 0 |

## Tried

- Talus size against distance with a free exponent: 3.9, 1.6, 2.6, 2.6 and 1.6 on the five slopes. Exponent 2 costs at most 0.05 in ln. Kept 2.
- Fan size with distance, exp(-k t): k 2.0, 2.2 and 1.25, so three fans, three numbers. With slope all three join. Kept slope.
- Creek: Lamb's size (2.34), its fourth root around a constant (1.86, my bar was 1.85: dropped), depth and slope free (1.56). Kept the last,
  written with drainage area.
- Lag cut 2, 3, 4 mm: scatter 1.41, 1.33, 1.35. Kept 3.
- Ordinary slope filling with (1 - sum) instead of its fourth power: the Sundial toe comes out far too fine. Dropped.
- Each test was seen to fail on a wrong value (nine changed copies). Nothing here was rendered or wired.

## Sources (opened tonight unless noted)

1. Gray 1971, thesis, McGill, table 6.3, as read by scout-talusfans.
2. Denny 1965, [USGS Professional Paper 466](https://pubs.usgs.gov/pp/0466/report.pdf), table 7, pages 47 and 48 read as images.
3. King and others 2004, [RMRS-GTR-131](https://research.fs.usda.gov/download/treesearch/6704.pdf), tables 1 and 7.
4. Foster 2012, [USGS SIR 2012-5178](https://pubs.usgs.gov/sir/2012/5178/sir2012-5178.pdf): depth 1.04 ft x (area in sq miles)^0.18, R2 0.48.
5. Wood, Graham and Wells 2005, [Catena 59, 205](https://www.resolutionmineeis.us/sites/default/files/references/wood-graham-wells-2005.pdf), table 1:
   pavements 12, 22 and 45 mm, cover 95, 87 and 69 %.
