# Talus as a landform: slope, sorting, block sizes, tone

2026-12-25, scout-talusfans, for `boulders`, `boulders-b2`, `alpine`, `view-lake`, `scout-landform`, `cause-talus`.

## What the engine should change

1. **Cover the whole fan.** On nine Yukon cones 82 to 99.7 % of the surface, 94 % on average, is coarser than 12.5 mm (Gray 1971, table 2.1; whole cones, not by position; no count from the Wasatch). The engine puts stone on 8 % of the top, 12 % of the middle and
   13 % of the foot (measured, last section). The cap on mapped soil and the reach of the walks both have to change.
2. **Cut the coarse tail.** Lidar: median b axis 0.13 m or less in the top 40 %, 0.2 to 0.3 m in the middle, 0.3 to 0.4 m at the foot, 90th
   percentile 0.3, 0.6 and 0.85 m. The engine's medians are close except at the foot (0.50 m); its 90th percentiles are 0.6, 2.1 and 2.2 m.
3. **Keep the sorting.** Blocks already start halfway down, as in the lidar.
4. **Speckle must rise downslope:** dark share 0 % at the top, 2 to 4 % in the middle, 6 % at the foot (sunlit fan, 1 km away).
5. **Freshness follows the chute:** 14 to 30 % rust-coloured fresh stone in the active strip, 1 to 3 % about 10 m beside it.
   `settle` gives every block the same random age.

## Measured: Lake Blanche, Sundial talus (lidar)

State survey, tiles 4194 and 4195, 20.8 returns per m2 in this window. Quartzite wall. 35 fall lines, 4 m apart at the start, on the
sheet north-east of the Sundial (UTM 12N, E 441690 to 441830 at the wall, N 4494640 to 4494950), wall foot to first trees.
Neighbouring lines run together lower down, so they are not 35 independent samples.
Tenths of the way from wall foot (1) to toe (10), medians:

| | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| Slope, degrees | 35 | 35 | 35 | 34 | 31 | 28 | 26 | 25 | 22 | 17 |
| Roughness, cm rms below 1.5 m scale | 10 | 9 | 10 | 8 | 16 | 16 | 20 | 26 | 25 | 30 |
| Median b axis, m (calibrated) | 0.15 | 0.13 | 0.13 | 0.11 | 0.21 | 0.22 | 0.26 | 0.32 | 0.31 | 0.37 |
| 90th percentile, m | 0.30 | 0.26 | 0.27 | 0.22 | 0.48 | 0.50 | 0.60 | 0.74 | 0.72 | 0.85 |
| Surface in blocks over 0.3 m, % | 10 | 9 | 9 | 7 | 30 | 31 | 41 | 52 | 50 | 60 |
| Surface in blocks over 1 m, % | 0 | 0 | 0 | 0 | 0 | 1 | 1 | 4 | 4 | 7 |

Sizes are not counted stones. I made block fields with known sizes, sampled them like the lidar (19 returns per m2, 3 cm noise) and
read the size off the roughness. Sizes under 0.15 m are an upper limit. The last tenth may hold some low shrubs. "Over 3 m" came out
as 0 at the median everywhere; single blocks that large do exist (below).

| Quantity | Value (spread) | Place | Method, source |
|---|---|---|---|
| Length down the slope; drop | 148 m (115 to 166); 83 m (57 to 96) | Sundial, NE sheet | lidar |
| Sag below a straight line | 5.6 % of the length (3.9 to 7.2) | same | lidar |
| Width of the sheet along the wall | about 600 m, unbroken | same | hillshade, by eye |
| Lone bumps over 0.35 m high, upper half | 46 per ha, 1.3 % of the area, largest 4 m across | same | lidar, 0.67 ha |
| Same, lower part | 499 per ha, 19 % of the area, largest 9 m across | same | lidar, 0.49 ha; the largest may be bedrock |
| Stripes across the slope: b axis 10th / 90th percentile | 0.07 / 0.31 m; one stripe about 9 m wide (4 to 20) | same, 3 contour lines | lidar |
| Slope of the top, middle, bottom third | 34 (32 to 37), 29 (24 to 34), 22 (19 to 30) deg | 172 fall lines under walls, 2 km2 | lidar, 10th to 90th percentile |
| Length; sag of those | 167 m (86 to 258); 5 % (3 to 7) | same | wall over 52 deg, not checked one by one for talus |

## Measured in photos (sRGB undone, camera curves not)

| Quantity | Value | File, pixel box |
|---|---|---|
| Dark share (under 0.35 of the median), top / middle / foot | 0 / 2 / 6 % | blanche/06: 205,248,240,268; 170,275,235,300; 150,300,270,325 |
| Same, other day | 0 / 4 / 22 % (foot box holds trees) | blanche/12: 290,430,330,450; 230,465,330,495; 215,500,420,540 |
| Same, rubble stripe, upper / foot | 12 / 19 % | olympus/ascent-05: 925,545,985,600; 1130,770,1240,860 |
| Gaps against lit faces (5th over 90th percentile) | 0.15 to 0.22 at 1 km; 0.04 to 0.06 where gaps are resolved | same boxes; ab055 1120,570,1260,680 |
| Fresh stone (red over green above 1.3) in the chute / 10 m beside it | 14 to 30 % / 1 to 3 % | alpine ab082, rows 880 to 960, columns 1180 to 1260 / 1060 to 1140 and 1300 to 1380 |
| Median red over green, same | 1.19 / 1.05 | same |
| Green share at the rim: from 0 to half | within 7 to 14 m | ab055 rows 560 to 640, columns 1010 to 1110 and 1460 to 1510, 0.137 m per px |
| Cecret Lake cone, foot: apparent b axis | median 0.5 m, 10 % of points over 1 m | ab055 1130,580,1230,655; 42 points by eye |
| Same, middle | median about 0.7 m, 25 % over 1 m, largest about 3 m | ab055 1330,480,1430,555; 34 points |

Scale comes from the solved camera pose and the 5 m terrain. Stones under 0.3 m cannot be seen there, so these medians are too high.
That cone is **not** sorted: its largest blocks lie in the middle. Fall sorting is a trend, not a law.

## Published

| Quantity | Value | Place | Source |
|---|---|---|---|
| Mean b axis, foot to top in 10 zones, igneous wall, cm | 53 33 23 15 13 12 16 12 13 9; 65 52 46 46 20 15 15 11 10 12 | Ogilvie Mts, Yukon | Gray 1971, table 6.3 |
| Same, metasediment wall, cm | 23 16 16 10 7 9 8 7 7 6; 19 19 11 9 10 9 8 7 6 8 | same | same |
| Foot over top | 6.0, 5.7, 3.7, 2.3 | same | from the table |
| Size variance that distance explains (log b) | 22 to 37 % | same, 1,000 stones per cone | table 6.2 |
| Surface finer than 12.5 mm | 5.8 % (0.3 to 18.3), nine cones | same | table 2.1 |
| Mean slope; steepest 30 m | 27.0 (23.1 to 32.1); 32.0 (27 to 38) deg, 31 cones | same | chapter 6 |
| Median b axis of whole fans, granodiorite | 0.25, 0.27, 0.42, 0.57, 0.58 m | Sierra Nevada | Verdian 2021, table 2 |
| Same, metasediment | 0.22 m | Conness Basin | same |

- J. T. Gray, PhD thesis, McGill, 1971: [scan](https://www.collectionscanada.ca/obj/thesescanada/vol2/QMM/TC-QMM-67745.pdf). Read as scanned text.
- J. Verdian and others 2021, [ESurf 9, 1073](https://doi.org/10.5194/esurf-9-1073-2021).

## Against the engine: measured with `talus-survey` and the unchanged code

Swarm tip 521029e0 (`layers/terrain-micro/src/talus.rs` md5 59057180), terrain pages v4, rock field v21q, processor only, pod 8.
`talus-survey` over 320 m around E 441760 N 4494800: mean cover small 0.059, blocks 0.014. It reports cover, not sizes, so a small probe
(not committed) asked the same library for its real blocks at 10,084 points on the 35 lidar fall lines and took the top one seen from above.
Engine ground against the lidar there: within 0.6 m for 90 % of the points, after the constant 16.45 m between the two height systems.

| | Top 40 % | Middle (tenths 5 to 7) | Foot (tenths 8 to 10) |
|---|---|---|---|
| Ground under stone, engine | **8 %** | **12 %** | **13 %** |
| Same, real (Yukon cones; not measurable in this lidar) | 82 to 99.7 %, whole cone (Gray 1971, table 2.1) | same | same |
| Median b axis, engine / lidar, m | 0.14 / 0.13 | 0.20 / 0.21 to 0.26 | 0.50 / 0.31 to 0.37 |
| 90th percentile, engine / lidar, m | 0.56 / 0.22 to 0.30 | 2.1 / 0.48 to 0.60 | 2.2 / 0.72 to 0.85 |
| Ground under blocks over 1 m, engine / lidar | 0.3 / 0 % | 2.3 / 0 to 1 % | 3.6 / 4 to 7 % |
| Blocks over 1 m among the stones placed, engine | 4 % | 20 % | 28 % |

- **My first finding was wrong.** A one-line model said the top third is empty and the rest is 73 to 95 % covered. In the engine the
  whole fan is nearly bare, and the first tenth has the most stone (19 %); tenths 3 and 4 have the least (3 %).
- **Cause 1, line 328:** the mapped rock share is about 0 on the fan, so small cover is capped at 0.10 and blocks at 0.30 (first found by `cause-talus`).
- **Cause 2, the walk:** divide that cap out and small cover is still only 0.19, 0.27 and 0.15 on average (top, middle, foot), blocks 0.01,
  0.12 and 0.37. No stone of either kind reaches 31 to 43 % of the points. Lifting the cap alone will not make a bare stone fan.
  This is arithmetic on the survey's values, not a second run.
- Sorting works: the medians follow the lidar at the top and in the middle. The upper tail is too coarse by a factor of 2 to 4, and the
  low share over 1 m comes from the missing cover: filled with the same mix, the foot would have far more than the measured 4 to 7 %.
- Counting stones that pass (`stop + 0.2 pass`), and `mu = 0.44 + 0.30 u` with a 3 m cap for blocks, helped in the model only.
  The model was wrong about the engine, so treat both as ideas to test, not as fixes.
- `scout-landform` lets debris rest at 35 degrees. Right for the top half; the foot should ease to about 20 degrees.

## Not found, not done

- No field count for Wasatch talus. Luckman 1973 (Jasper) and Perez 1998 (Chaos Crags) sit behind bot checks: not read, not used.
- No published lichen share against distance from the chute. The colour numbers come from one photo and one cone.
- No granite fan measured here. Little Cottonwood is the gap.

**What would prove it wrong:** a tape count of 100 stones each at top, middle and foot of the Sundial sheet.
