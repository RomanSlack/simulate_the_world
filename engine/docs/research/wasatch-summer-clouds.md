# Clouds of a Wasatch summer day, in numbers

scout-cloudstats, 2026-12-25. Adds to `clouds-orbit-to-ground.md` (orbit view, published size laws) and to ADR 0098 on `swarm/scout-clouds` (cumulus shape).

## What the engine should change

1. **Give noon cumulus to the high ground.** At 12:20 cumulus covers 1% of the valley floor and 22% of the ground above 2,700 m (nine cumulus scenes); over all 56 July and August scenes with some cloud, 6% and 21%. Check the ridge term (`RIDGE_GAIN` 0.4) against these two pairs; it is not in the cover calibration.
2. **Give the excess a clock.** The Wasatch has 14 to 15 points more cloud than the valley at 13 and 14 h, 7 at 11 h, and about 1 from 18 h on. The ridge term has no hour in it.
3. **Vary the base from day to day.** The base of the default day (about 4.0 to 4.3 km above the valley) fits that day's sounding (3.9 km) but is high for summer: the usual afternoon base is 3.0 km above the valley (2.7 to 3.4).
4. **Let width run from 200 m to several km.** Counts fall by a factor of 1.8 per doubling of width up to 1.6 km and by 3.5 to 4 above. Clouds of 500 m and more stand 1.7 cloud widths apart.
5. **Keep outlines crisp and small clouds bright.** Sunlit tops go from sky to cloud in about 15 m. Only deep clouds have dark bases; small ones keep a third to most of the lit side's brightness.

## Measured

Hours are MDT (UTC-6) unless marked. AGL is height above Salt Lake City airport (KSLC, 1,288 m). "Own" means computed or measured for this page.

| Quantity | Value | Place, season | Method | Source |
|---|---|---|---|---|
| **Base** | | | | |
| Lowest layer between 1.2 and 4.6 km AGL, 14 to 18 h | median 2,970 to 3,050 m AGL (quartiles about 2,700 and 3,350), so 4.3 km above sea | KSLC, JJA 2016 to 2025, about 830 reports per hour | own count, routine METARs; coarse height steps, partly estimated by eye | [1] |
| The same at 10, 12, 20 h | 3,350; 2,740; 3,050 m AGL | same | same (morning layers are often not cumulus) | [1] |
| Condensation level of a mixed parcel (lowest 100 hPa) | median 3,510 m AGL (quartiles 2,970 and 3,930) | KSLC, JJA 2016 to 2025, 914 soundings at 00 UTC | own calculation | [2] |
| Evenings when the mixed layer gets within 200 m of it | June 34%, July 37%, August 28% | same | same | [2] |
| 125 m per K of dew point spread, hourly normals, July | 2,630 m at 10, 3,090 at 12, 3,330 at 14, 3,450 at 16, 2,570 at 20 (hour as printed in the file) | KSLC, 1991 to 2020 | own calculation | [3] |
| Reported lowest base minus that rule, 14 to 17 h | median -470 m (quartiles -980 and -100) | KSLC, JJA 2016 to 2025 | own | [1] |
| Middle of the cumulus above the ground under it, 12:20 | 0.85 to 2.75 km, median 2.1 km; 4.3 km above sea | Wasatch, 9 scenes | own, shift between cloud and shadow; weak match (r 0.11 to 0.30), so rough | [4] |
| Freezing level | median 5,050 m above sea (4,780 to 5,340) | KSLC, JJA, 00 UTC | own | [2] |
| **Cover** | | | | |
| Greatest cover of any layer at 15 h: clear, few, scattered, broken, overcast | 4, 33, 32, 30, 1% of days | KSLC, JJA 2016 to 2025 | own count | [1] |
| The same at 10 h | 15, 34, 20, 29, 2% | same | same | [1] |
| The same, 1.2 to 4.6 km layers only, 15 h: none, few, scattered, broken, overcast | 8, 60, 22, 9, 1% | same | same | [1] |
| Afternoon type (median, 12 to 18 h): clear, few, scattered, broken, overcast | June 3, 35, 24, 36, 2%; July 3, 37, 32, 28, 1%; August 8, 34, 29, 29, 0% | same, 300, 310, 310 days | same | [1] |
| Valley, hours 10, 12, 14, 16, 18, 20 | 32, 31, 32, 34, 40, 42% | below 1,500 m, June to August 2023 and 2024, 46 days | own, GOES-18 cloud mask, all cloud types, shifted for a 4.5 km cloud | [5] |
| Wasatch, same hours | 38, 43, 47, 45, 41, 44% | above 2,300 m | same; excess over the valley 0.06, 0.12, 0.15, 0.11, 0.01, 0.02 (standard error 0.03) | [5] |
| **Ridges before the valley** | | | | |
| Cumulus cover at 12:20 by ground height: below 1,500, to 1,900, to 2,300, to 2,700, above 2,700 m | 1, 7, 9, 15, 22% | Salt Lake City to Morgan, 60 x 60 km, 9 scenes picked by eye as cumulus | own, Sentinel-2 red band against a clear-sky median; below 1,500 m with a filter against bright roofs | [4] |
| The same, every July and August scene with 3 to 45% cloud in the tile | 6, 5, 8, 12, 21% | 56 scenes, 2018 to 2025, any cloud type | same | [4] |
| Towering cumulus in the report | 5% at 10, 19% at 12, 33% at 14, 37% at 15, 24% at 18, 10% at 20 h; first mention on half of such days by 13 h | KSLC, JJA | own word count | [1] |
| **Size and spacing (at 12:20)** | | | | |
| Clouds per doubling of width from 200 m | 1089, 588, 322, 93, 23, 13 (2,792 clouds of 150 m and more) | 9 cumulus scenes, ground above 1,500 m | own; touching clouds count as one | [4] |
| Width of the cloud that halves the cloudy area | 4.7 km; 77% of the area is in clouds over 1.6 km | same, dominated by the cloudier scenes; at 3 to 5% cover (2019-08-01, 2021-08-20) the widest cloud is 2.5 and 3.0 km | same | [4] |
| Nearest neighbour, centre to centre | all: median 790 m (530 to 1,240); 500 m and wider: 1,730 m (1,300 to 2,460), 1.7 widths (1.2 to 2.8) | same | same | [4] |
| Length over breadth in plan | 1.7 (1.4 to 2.1) | same, 300 m and wider | same | [4] |
| Mean chord | about 1 km (exponential, B 0.93 to 1.1 per km) | Oklahoma, summers 2000 to 2004 | radar time times wind | [6] |
| **Shape** | | | | |
| Depth over width | mostly 0.25 to 2, no single relation | Oklahoma, same | cloud radar | [6] |
| Height over width as seen from the ground | 7 clouds 380 to 1,680 m wide: 0.20 to 0.57, median 0.30 | Virginia, late June, 11:50 | own, c107058428, METAR base 1,190 m at the site, 28 mm lens | [7] |
| The same, 9 clouds of mountain photos | 0.22 to 0.58, median 0.40 | Yellowstone, Nevada, New Jersey | own, silhouettes in c87767182, -117, -118, -131, c34699323, c198933128 | [7] |
| Base line, scatter about a straight line | 8 to 15 m for five clouds 0.4 to 1.3 km wide; about 70 m for two ragged ones of 1.7 and 1.9 km | c107058428 | own; one pixel is 6 to 13 m | [7] |
| Top line, scatter about a parabola | 9 to 44 m, one to three times the base's | same | same | [7] |
| **Edge** | | | | |
| Sky to sunlit top, 20 to 80% | median 15 m (10th to 90th percentile 7 to 40 m); an upper limit, one or two pixels | c107058428 | own, red channel | [7] |
| The same from above | median 82 to 90 m (10th percentile 40 m) | Wasatch, 3 scenes, 10 m pixels | own; includes sloping sides and light spread sideways | [4] |
| Rise of liquid water at the edge | at least 0.02 g/m3 per m in over 75% of passes, greatest about 0.15, so 0.5 g/m3 within 3 to 25 m | Florida cumulus, 1995 | aircraft, 10 Hz | [8] |
| **Base against lit side** | | | | |
| Deep clouds, luminance ratio | 0.09, 0.11, 0.13, 0.25, 0.27, 0.43; median 0.19 | c87767131, c198933128, c87767182, c87767117, -118, c34699323 | own, boxes below | [7] |
| Small clouds | 0.36, 0.65, 0.85 (the lit side is clipped in 15 to 72% of its pixels, so the true ratios are lower) | c107058428 | same | [7] |
| Deep base against the sky beside it | 0.6 and 0.85 in two photos, 2.5 to 2.9 in four | same six | same | [7] |

The luminance ratios come from camera JPEGs with the sRGB curve undone. The camera's own contrast curve is still in them and makes bases look darker than they are, so compare them only with an engine image that went through a similar curve. `shade-truth` found by path tracing (its note of 00:14) that thick engine bases are 1.8 to 2.1 times too dark from below; these photos do not contradict that.

Photo boxes (x, y, width, height in the 1,280 px files; base, then lit side): c87767182 512,632,256,32 and 528,152,96,64. c87767117 256,324,224,19 and 464,136,96,48. c87767118 672,304,400,19 and 608,160,96,40. c87767131 400,600,480,22 and 528,344,160,64. c34699323 128,272,160,19 and 192,184,128,32. c198933128 400,696,288,22 and 320,344,96,64. c107058428 200,490,90,20 and 290,425,40,20; 860,500,60,12 and 930,430,80,25; 330,598,130,14 and 400,570,60,14.

## The engine now

| Quantity | Engine | Against the numbers above |
|---|---|---|
| Default sky `era5-2012-06-25T18` (`apps/stw/src/engine.rs:2411`, swarm tip) | no low cloud; mid cloud 12% over the valley, 18% over the Wasatch, from 4,760 and 5,290 m | a noon sky without cumulus |
| Home view, `-blcu` at 19 to 21 UTC (`pipeline/clouds/bl_cumulus.py`) | base 5,240 to 5,580 m above the ellipsoid, 3.95 to 4.3 km AGL | that evening's sounding gives 3,900 m AGL; KSLC reported FEW090 BKN120 (2,740 and 3,660 m) at 15:53 |
| Cover of that layer | valley 0.07 to 0.10, Wasatch 0.09 to 0.14 | "few" is right for a valley afternoon (60% of days); the contrast between the two is weaker than measured at noon |
| Base rule | surface temperature and dew point, 125 m per K | a mixed parcel gives less spread; the rule is above the reported base by 470 m in the median |
| Ridge term (`orography.rs`, `RIDGE_GAIN` 0.4, `swarm/clouds`) | shifts the threshold by -0.14 below 1,500 m and +0.22 above 2,700 m (own average of `orography.f16` over the same bands) | not turned into cover here; count generated cover in the five bands and compare |
| Edge skin (`clouds_common.slang`, `cl_cumulus_sigma`, `swarm/clouds`) | 25 m on towers, up to about 250 m on scraps and rims | towers fit; no measurement here for scraps |

A test that could prove point 1 wrong: run `valley_view sizes` with the ridge term over the 60 x 60 km box (UTM 12N 412000 to 472000, 4491000 to 4551000) and print cover by ground height. Noon is right if the ratio of the top band to the bottom band lies between 4 (all clouds) and 20 (cumulus only).

## Not found, and limits

- No ceilometer record, and no report of the hour cumulus first forms over the ridges: KSLC remarks name mountains in 10 of 22,146 reports. The onset above comes from hourly cloud masks with 2 km pixels, which miss small cumulus.
- Sentinel-2 passes only at 12:20. Sizes later in the day are not measured. Pixels were averaged to 20 m, and clouds under 150 m were left out.
- The nine cumulus scenes were chosen by eye: 2018-06-17, 2019-08-01, 2021-06-26, 2021-07-21, 2021-07-31, 2021-08-20, 2022-07-06, 2022-07-21, 2022-07-31.
- Photos are not from the Wasatch. Heights in Virginia assume a flat base at the reported height.

## Sources

1. KSLC METARs, Iowa Environmental Mesonet: https://mesonet.agron.iastate.edu/request/download.phtml
2. KSLC soundings, Iowa Environmental Mesonet: https://mesonet.agron.iastate.edu/archive/raob/
3. NCEI hourly normals: https://www.ncei.noaa.gov/data/normals-hourly/1991-2020/access/USW00024127.csv
4. Copernicus Sentinel-2 L2A, tile 12TVL: https://earth-search.aws.element84.com/v1 ; ground height from Copernicus GLO-90
5. NOAA GOES-18 ABI clear sky mask: https://noaa-goes18.s3.amazonaws.com/index.html#ABI-L2-ACMC/
6. Berg, Kassianov, Long and Gustafson 2006: https://arm.gov/publications/proceedings/conf16/extended_abs/berg_lk.pdf
7. Photos `/data/stw/refs/valley-view/clouds/selected`, pages and licences in its `manifest.jsonl`; KIAD METAR from [1]
8. Blyth, Lasher-Trapp and Cooper, AMS paper 5.1: https://ams.confex.com/ams/pdfpapers/42299.pdf
