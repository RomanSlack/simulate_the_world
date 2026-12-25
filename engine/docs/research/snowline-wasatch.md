# Snow over the year in the central Wasatch (scout-snowline, 2026-12-25)

What the engine should change, most visible first:
1. **North and south slopes differ by 200 to 400 m of snow line from March to June, and melt out 15 to 32 days apart.** The merged snow-ice cover knows no aspect below 1 km. `swarm/scout-snowwater-snow` (`lay.rs`) adds it, but its sun term only grows from day 75; the difference is already there in late February.
2. **`alpine.rs` `snow_threshold` is right for mid June, leaves 30 to 40 times too much snow in mid July and only a quarter of the snow in April.** Knots that fit the measured median year are in section 5.
3. **The depletion curve in `pipeline/snow/build.py` covers too much at 5 to 60 cm** (0.92 against 0.76 at 20 to 30 cm in winter; 0.84 against 0.49 in spring). The 2013-02-01 fit is white at 2 cm.
4. **Shedding starts too low for walls seen from afar:** 10 m pixels of 55 to 60 degrees are mostly snow in 80% of cases in a median February or March scene; the engine expects 31%.
5. **`world-state` computes no snow at all** (only the word "snow-load" as a cause of tree death), so there is nothing there to compare. Snow for a date exists only for the 8 instants built in `field/v1`.

Tags: **[M]** measured here from public data; **[P]** read in the paper. Study box for satellites: 40.50 to 40.80 N, 111.83 to 111.53 W (Mill Creek to Little Cottonwood).

## 1. Snow line by half month and aspect [M]

Landsat 8 and 9 Collection 2 surface reflectance, 311 scenes April 2013 to November 2026, path 38 row 32. Snow: NDSI > 0.4 and green > 0.1. Open ground only (ESA WorldCover tree share < 20%), 10 to 45 degrees, sunlit. Line: height that best splits bare from white. Median of all clear scenes; the middle half of scenes lies within about 50 to 300 m of it from March to June and up to 1,000 m in autumn and midwinter, when single storms decide. "top": under half covered even at 3,400 m.

| Half month | N | E | S | W | | Half month | N | E | S | W |
|---|---|---|---|---|---|---|---|---|---|---|
| Jan 1 | 1700 | 1700 | 1600 | 1500 | | May 1 | 2500 | 2600 | 2700 | 2600 |
| Jan 2 | 1700 | 1800 | 2000 | 1850 | | May 2 | 2700 | 2900 | 3000 | 2800 |
| Feb 1 | 1800 | 1800 | 1900 | 2000 | | Jun 1 | 3000 | 3100 | 3350 | 3300 |
| Feb 2 | 1700 | 1800 | 2000 | 1900 | | Jun 2 | 3350 | 3400 | top | top |
| Mar 1 (5 scenes) | 1750 | 1900 | 2000 | 1850 | | Jul to Sep | top | top | top | top |
| Mar 2 | 1900 | 2100 | 2300 | 2100 | | Oct 1 / 2 | 3000 / 3050 | 3200 / 3150 | 3300 / 3200 | 3100 / 3100 |
| Apr 1 | 2100 | 2300 | 2400 | 2300 | | Nov 1 / 2 | 2700 / 2150 | 2900 / 2300 | 3100 / 2500 | 2900 / 2450 |
| Apr 2 | 2200 | 2400 | 2500 | 2400 | | Dec 1 / 2 | 2300 / 1400 | 2300 / 1400 | 2500 / 1400 | 2400 / 1400 |

## 2. Melt-out: date when half of the open ground is bare [M]

Same scenes, logistic fit over all years. Brackets: 80% to 20% snow, which mixes patchiness with differences between years.

| Height (m) | N | E | S | W |
|---|---|---|---|---|
| 1800 to 2000 | 22 Mar | 6 Mar | 4 Mar | 6 Mar |
| 2000 to 2200 | 6 Apr | 24 Mar | 10 Mar | 21 Mar |
| 2200 to 2400 | 25 Apr (8 Apr to 11 May) | 7 Apr | 24 Mar (1 Mar to 15 Apr) | 8 Apr |
| 2400 to 2600 | 11 May | 28 Apr | 17 Apr | 29 Apr |
| 2600 to 2800 | 28 May (18 May to 6 Jun) | 17 May | 9 May (22 Apr to 25 May) | 16 May |
| 2800 to 3000 | 6 Jun | 31 May | 21 May | 31 May |
| 3000 to 3200 | 19 Jun (6 Jun to 1 Jul) | 7 Jun | 4 Jun (28 May to 10 Jun) | 6 Jun |
| 3200 to 3400 | 22 Jun | 13 Jun | 6 Jun | 8 Jun |

## 3. Snowpack at stations [M]

NRCS SNOTEL daily records from the [AWDB service](https://wcc.sc.egov.usda.gov/awdbRestApi/services/v1/data), water years 1991 to 2020. SWE in mm / depth in cm, medians on the first of the month. Depth sensors start around 1997 to 2004, so depth has 17 to 24 years, SWE up to 30. My 1 April SWE medians equal the official NRCS ones within 2 mm at all ten stations. Stations stand in sheltered flat clearings: deeper and later than open slopes at the same height.

| Station (m) | Dec | Jan | Feb | Mar | Apr | May | Jun | peak SWE, date | bare: 10%, median, 90% of years |
|---|---|---|---|---|---|---|---|---|---|
| Louis Meadow 2054 (21 y) | 69/36 | 206/74 | 320/107 | 401/127 | 368/84 | 0/0 | 0 | 483, 17 Mar | 17 Apr, 30 Apr, 15 May |
| Dry Fork 2188 (26 y) | 64/27 | 147/62 | 234/86 | 309/110 | 363/114 | 133/42 | 0 | 396, 30 Mar | 23 Apr, 7 May, 19 May |
| Parleys Summit 2313 | 69/36 | 156/69 | 255/99 | 325/127 | 358/104 | 97/10 | 0 | 399, 29 Mar | 13 Apr, 6 May, 18 May |
| Farmington 2414 | 126/58 | 300/119 | 533/170 | 676/206 | 843/211 | 814/173 | 0 | 921, 12 Apr | 18 May, 31 May, 17 Jun |
| Lookout Peak 2484 | 112/46 | 232/100 | 398/149 | 568/189 | 698/192 | 579/150 | 0 | 729, 12 Apr | 11 May, 27 May, 11 Jun |
| Timpanogos Divide 2493 | 76/37 | 179/84 | 307/124 | 398/141 | 456/119 | 279/34 | 0 | 476, 30 Mar | 26 Apr, 13 May, 2 Jun |
| Brighton 2679 | 104/43 | 213/79 | 333/119 | 439/132 | 547/135 | 464/91 | 0 | 606, 11 Apr | 10 May, 25 May, 13 Jun |
| Mill-D North 2725 | 100/41 | 215/91 | 380/126 | 511/164 | 636/157 | 470/104 | 0 | 686, 13 Apr | 3 May, 22 May, 14 Jun |
| Snowbird 2795 | 147/57 | 293/126 | 517/184 | 701/227 | 927/240 | 1030/199 | 377/48 | 1113, 27 Apr | 27 May, 13 Jun, 29 Jun |
| Thaynes Canyon 2822 | 112/46 | 216/86 | 323/122 | 448/152 | 535/157 | 536/122 | 0 | 627, 15 Apr | 16 May, 29 May, 20 Jun |

Snow that stays begins between 23 October (Thaynes) and 10 November (Louis Meadow). On melting days with a mean above 0 C (April to June 2005 to 2020, 5 stations) the pack loses 3.3 to 4.1 mm of water per degree and day; median day 20 to 30 mm, 90% day 36 to 58 mm.

**Valley floor**, NOAA [GHCN-Daily](https://www.ncei.noaa.gov/pub/data/ghcn/daily/), 1991 to 2020, days with at least 2.5 cm lying. Share of days / median depth on those days:

| Station (m) | Dec | Jan | Feb | Mar | days a year: median (10 to 90%) | deepest of the year | longest spell |
|---|---|---|---|---|---|---|---|
| Salt Lake airport 1288 (30 y) | 44% / 5 cm | 52% / 8 | 32% / 8 | 9% / 5 | 43 (19 to 74) | 18 cm | 19 days |
| Bountiful Bench 1509 (30 y) | 76% / 15 | 81% / 20 | 70% / 18 | 31% / 10 | 92 (67 to 113) | 36 | 46 |
| Cottonwood Weir 1520 (16 y) | 72% / 13 | 72% / 15 | 53% / 15 | 18% / 10 | 69 (43 to 89) | 38 | 40 |
| Mountain Dell 1652 (8 y) | 72% / 18 | 97% / 28 | 67% / 28 | 16% / 10 | 84 (57 to 99) | 44 | 60 |

So a white valley floor is about an even chance in January and unusual in March; the benches 200 m higher are white about twice as long.

## 4. Slope limit and depletion curve

**Slope [M].** Sentinel-2 L2A (its tile ends at 40.65 N, so the southern half of the box), 41 clear February and March scenes 2016 to 2026, open sunlit 10 m pixels above 2,400 m, slope from the USGS 3DEP 10 m model; share of pixels that are mostly snow (NDSI > 0.4, green > 0.15). In August the same test finds at most 0.2% on slopes over 50 degrees, so bare rock is not misread.

| Slope (degrees) | 30-35 | 40-45 | 45-50 | 50-55 | 55-60 | 60-65 | 65-70 | 70-75 |
|---|---|---|---|---|---|---|---|---|
| Median scene, all aspects | 99% | 97 | 94 | 87 | 80 | 69 | 58 | 48 |
| Barest tenth of scenes | 79 | 58 | 46 | 31 | 20 | 11 | 10 | 4 |
| South faces, pooled | 89 | 80 | 75 | 67 | 60 | 52 | 47 | 40 |
| Engine, `lib.rs` 58 to 62 (start 40, full 60, shed 0.8), mid bin | 100 | 91 | 73 | 53 | 31 | 20 | 20 | 20 |

There is no sharp limit. A 10 m slope blurs walls, so real wall angles are steeper than the bin, and steep north walls were too dark to count. **[P]** [Sommer et al. 2015](https://doi.org/10.3389/feart.2015.00073): laser scans of a 50 degree rock face found snow at every angle; ground over 60 degrees held 10% of the snow **mass**. They list limits of 45 to 70 degrees from older work, larger on finer grids.

**Depletion [M].** Share of open ground with snow (Landsat) in 1 km cells against SNODAS depth the same day; 112 clear days, 47,876 cells.

| Depth (cm) | 2-5 | 5-10 | 10-20 | 20-30 | 30-45 | 45-60 | 60-80 | 80-100 | over 130 |
|---|---|---|---|---|---|---|---|---|---|
| Nov to Feb | 0.14 | 0.30 | 0.52 | 0.76 | 0.83 | 0.89 | 0.92 | 0.93 | 0.96+ |
| Mar to Jun | 0.03 | 0.10 | 0.29 | 0.49 | 0.43 | 0.50 | 0.74 | 0.92 | 0.98+ |
| Engine, December 2026 fit, on the Nov to Feb cells | 0.29 | 0.52 | 0.76 | 0.92 | 0.97 | 0.99 | 1.00 | 1.00 | 1.00 |

Fits: tanh(d / 0.26 m) for November to February (mean error 0.153, bias +0.014; the engine's December parameters on the same cells 0.157, +0.105); tanh(d / 0.67 m) for March to June. Spring cells are nearly all or nothing (quartiles 0.02 and 1.00 at 45 to 60 cm), so much of the spring curve is SNODAS placing the snow line in the wrong cell, not patches inside a cell. **[P]** [Helbig et al. 2015](https://doi.org/10.5194/hess-19-1339-2015), eq. 7: f = tanh(1.30 d / sigma), sigma the peak-winter spread of depth, fitted on alpine depth maps: the same form.

## 5. Patches into July [M], and the alpine layer

Sentinel-2, 10 m, above 2,500 m, 40.50 to 40.65 N (91 km2 above 2,900 m). Snow area, interpolated to the date per year, scaled for cloud:

| | 15 Jun | 1 Jul | 15 Jul | 1 Aug |
|---|---|---|---|---|
| Median year (km2) | 8.6 | 1.2 | 0.04 | 0.007 |
| Leanest and richest year | 1.6 (2021), 60 (2019) | 0.03, 18 | 0.001, 3.9 | 0.001, 0.26 |
| `alpine.rs` score, my port, knots of swarm tip 40c8a450 | 6.6 | 3.4 | 1.8 | 0.6 |
| Threshold that gives the median year (now 0.74, 0.84, 0.92, 1.02) | 0.70 | 0.97 | 1.11 | 1.14 |

- **Size in July:** half of the patches are under 200 to 600 m2, one in ten over 1,000 to 5,000 m2. Largest on 14 to 16 July: 0.15 km2 in 2023, 3,000 m2 in 2020.
- **Place, 1 to 20 July, snow-rich to lean years:** 57 to 90% of the snow faces north (24% of the ground does), 57 to 96% lies in hollows more than 2 m below the 150 m mean (37% of the ground), 50 to 95% within 100 m below ground steeper than 45 degrees (52%). Median height 3,040 to 3,200 m, median slope 25 to 37 degrees. Gullies, wall feet and avalanche runouts overlap and were not separated.
- `swarm/alpine` ff9c7917 already moved the 21 July knot from 0.96 to 1.00: by interpolation that leaves about 1.3 km2 in mid July. Suggested knots: day 166 0.70, 182 0.97, 196 1.11, 213 1.14, 241 1.18.
- **Before June** the score cannot do the job: half of the ground above 2,900 m needs a threshold of 0.06, 95% needs -0.44. Measured cover there is about 100% in April; the engine's 0.44 gives 25%. Winter and spring belong to snow-ice.

## 6. Limits and what I did not find

Clear days only, so days inside storms are missing. Snow under trees is not seen; shrubs hide thin snow. `alpine.rs` was ported to Python on 10 m ground, not run; noise as a normal spread of 0.02. The snow fields were not rendered. A same-cell test of north against south had enough cells only in February (0.77 against 0.54, 32 cells), November and December. I found no published Wasatch table by aspect; two conference and journal papers on Wasatch snow cover turned up in search but I did not read them and use nothing from them. Scripts and per-scene tables: `/home/roman/stw-swarm-scratch/scout-snowline` and `stw-pod5:/root/scout-snowline`.
