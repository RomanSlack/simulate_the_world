# Wavelengths from 10 m to 3 m

2026-12-25, lane `band-10-3`. At 1080p and 60 degrees one pixel is 0.97 mm per metre of distance, so this band is
2 to 10 pixels wide from 1 to 2 km and 10 to 30 pixels at 300 m: it decides whether a face reads as rock or as cloth.

## 1. What draws here today (read from the code, not run)

Merged code is `origin/swarm/2026-12-25` as of 00:20. Fade: ADR 0010 weights, full above 4 pixels per cell, gone under 2.

| Ground | Relief | Colour | Kind |
|---|---|---|---|
| All, inside the lidar | L23 pages, 1.2 m cells (549,474 pages), Catmull-Rom, `terrain.slang:351`. Normal tiles carry it to the pixel up to about 1.2 km, coarser means beyond. | 30 m albedo pages: nothing under 60 m. | Relief is measured. Colour is **nothing**. |
| All, outside the lidar | `refine_noise`, `terrain.slang:358-390`: one Gaussian octave each at cells of about 2.4, 4.9 and 9.8 m. RMS 0.085, 0.18, 0.37 m at 35 degrees, falling with slope to a tenth. | the same | **Plain noise**, the same in every direction |
| Rock | shading only: 4 m blocks, `rockface.slang:270`: height range 0.8 m, tilt 0.16, all times `busy` (0.26 on quiet slabs, 1 in broken rock). Levels are 32, 16, **4**, 1 m: a factor of 4 is skipped, 8 m has no level. | the same blocks' tone +-10 %; 8 m noise in iron 0.14 (`:269`) and in crust | Structure, one block owns relief and colour. It does not know the relief of the pages. |
| Rock edge | 2.4 m mask cells from slope, `rock.slang:589`, frayed by blocks of 2 and 0.5 m | rock against soil | Structure from slope. geology-0006 found slope alone places bare ground no better than chance. |
| Soil | `materials`, octaves w 10 and 11 (4 and 8 m cells), `materials/src/lib.rs:131`: slope 0.043 rad each | SD 0.08 each | **Plain noise. Relief and colour are drawn from two different seeds** (`STREAM_RELIEF`, `STREAM_ALBEDO`), so they cannot agree. Only with `--materials`. |
| Talus | blocks up to 9 m as geometry (`talus.rs:11`), few over 3 m; else as soil | tone per block | Structure for blocks, noise for the sheet |
| Turf | nothing of its own | grass density at 4.9 m, one seventh of the patch field (`grass.slang:284`); steppe patches from 4.9 m (`steppe.slang:458`); alpine: 8 m noise and 4 m scrub clumps (`alpine.slang:197, 236`) | **Plain noise** |

Waiting on branches: `slopes` (ADR 0104) draws brush crowns at 4 m and rills at 16 m, as noise averaged down the fall
line. `slopes-b2` (ADR 0172) has soil depth and wetness from the relief in 9.5 m cells and below that `fray`: value noise
at 9.5, 4.8 and 2.4 m that does not look at the ground. `terrain-b` replaces the blocks by `joints.slang` (6 m blocks, real joint
sets). `scout-landform` and `terrain-a-b2` rebuild pages; their 4 to 16 cell octaves are 22 to 30 % low on Olympus.
The `form-*` lanes add relief from 32 to 0.5 m and say nothing about colour.

**Emptiest: soil and turf on slopes.** Rock has structure here. On soil the relief is measured but the colour is noise that
ignores it, and outside the lidar both are noise that ignore each other.

## 2. What reality has

### Relief (ran)

RMS height of waves from 3.2 to 9.6 m (difference of Gaussians, sigma = wave / 5) in tiles of 64 m, median per slope. Slope is that of the
ground smoothed to 29 m. Sources: 110 windows of USGS 1 m lidar (`band-10-3.windows.json`; those above 1,750 m count as mountain) and
UGRC 0.5 m lidar of 2013 averaged to 1 m (51 files: mountain, foothill, fan; tiles near holes left out). Test = square kilometres with (E + N) % 3 = 0.

| Slope | fit: 3.2 to 9.6 m, m | test | tiles fit / test | today's noise / test | 9.6 to 28.8 m, fit | test |
|---|---|---|---|---|---|---|
| 0.05 to 0.1 | 0.024 (fans only) | 0.040 | 309 / 15 | | 0.055 | 0.119 |
| 0.1 to 0.2 | 0.054 | 0.043 | 499 / 153 | | 0.159 | 0.118 |
| 0.2 to 0.3 | 0.053 | 0.055 | 145 / 195 | 0.99 | 0.178 | 0.200 |
| 0.3 to 0.4 | 0.075 | 0.064 | 156 / 260 | 1.19 | 0.232 | 0.271 |
| 0.4 to 0.5 | 0.066 | 0.064 | 249 / 250 | 1.54 | 0.232 | 0.260 |
| 0.5 to 0.6 | 0.068 | 0.078 | 362 / 316 | 1.54 | 0.238 | 0.271 |
| 0.6 to 0.7 | 0.082 | 0.079 | 740 / 522 | **1.80** | 0.257 | 0.228 |
| 0.7 to 0.8 | 0.103 | 0.123 | 813 / 465 | 1.24 | 0.318 | 0.396 |
| 0.8 to 0.9 | 0.201 | 0.218 | 397 / 210 | 0.70 | 0.613 | 0.681 |
| 0.9 to 1.0 | 0.329 | 0.365 | 204 / 119 | **0.42** | 0.990 | 1.086 |
| 1.0 to 1.2 | 0.498 | 0.477 | 231 / 137 | **0.32** | 1.442 | 1.464 |
| 1.2 to 1.5 | 0.656 | 0.697 | 122 / 60 | **0.22** | 1.863 | 1.937 |

Every row averages mountain, foothill and fan (geometric mean), as far as each has 10 tiles. The two mountain surveys, fit: 0.071 and 0.074 at a slope of
0.45, 0.087 and 0.070 at 0.65, 0.236 and 0.171 at 0.85, 0.477 and 0.521 at 1.1.

- **From a slope of 0.25 to 0.7 the amount hardly changes; from there to 1.1 it grows six times.** That jump is where soil ends and rock begins.
- Under 0.2 the kind of ground decides, not the slope: fans 0.038 m, foothills 0.049, mountain benches 0.087.
- Kurtosis 4.5 to 7.5: the relief stands in patches with quiet ground between. Gradients along and across the fall line differ by at most 1.5
  times: no strong grain downhill at this size.
- **How sure:** two surveys (2013 and 2020) of the same 540 tiles correlate at 0.76 to 0.81 on slopes under 0.7 and at 0.63 to 0.68 over 1.0, and the older
  one is 20 to 28% smoother there. So rock is uncertain by about a quarter, and part of it is survey error. It does not change the conclusion.
- Independent check: band-3-1 (its Hann spectrum, 0.5 m) has 0.064 m for foothills and 0.10 m for steep mountain at 4 to 8 m, 0.49 m for bare rock.

### Colour against relief (ran)

34 windows of 512 m, NAIP 0.6 m of 2018 and 2021 on 1 m lidar, both filtered to 3.2 to 9.6 m. The numbers in brackets are windows that hold this ground; one window can hold several.

| Ground | Tone, SD | Correlation of tone with height | with local steepness |
|---|---|---|---|
| Rock (2 fit windows 2018; 7 fit, 7 test 2021) | 0.14; 0.17, 0.19 | -0.01; -0.02, -0.04 | **+0.24; +0.14, +0.13** |
| Stones, talus (2; 7, 9) | 0.07; 0.12, 0.11 | 0.00; -0.06, -0.06 | +0.05; +0.01, -0.01 |
| Slopes with plants (7 fit, 4 test 2018; 2, 6) | 0.30, 0.24; 0.29, 0.22 | -0.02, -0.04; -0.04, -0.03 | +0.04, +0.01; 0.00, -0.01 |
| Rock and plants mixed (7, 4; 3, 2) | 0.32, 0.26; 0.32, 0.33 | -0.02, -0.01; -0.05, -0.01 | +0.09, +0.08; +0.04, +0.05 |

The control (relief turned by 180 degrees) gives 0.00 to 0.03. Errors of registration hide up to about half of a link, so the true ones are at most about twice as large.

- **The brief's idea that relief and colour vary together does not hold at this size.** Soil and turf colour does not know whether it is on a lump or in
  a hollow of 3 to 10 m. The noise that ignores the relief is right about that. What it lacks is contrast: SD 0.08 per octave when `--materials` is on, against
  0.24 to 0.30 for the band on slopes with plants, because plants come in clumps.
- **On rock colour follows steepness**, weakly: the steepest fifth is 3 to 5% brighter, the flattest fifth 3 to 5% darker.

## 3. The fix: a measured law, not a generator

`layers/terrain/src/landforms/band_10_3.rs`: `target(slope)`, the amount above; `today(slope)`, what `refine_noise` draws; `left(slope, forms)`, what
the noise should still add beside the landforms. For generated pages only (outside the lidar).

How to use it: scale the noise octaves with cells of 2 to 8 m by `left(slope, forms) / today(slope)`, **at most 1**. Hillshade on three test windows
(ran, rebuilt noise): `/home/roman/stw-swarm-scratch/live6/band-10-3-03.jpg`. On the two soil slopes the relief of the band goes from 0.139 and 0.137 m to 0.099 and 0.097
(lidar 0.124 and 0.177) and the ground looks calmer and closer to the lidar, though still lumpier: right amount, wrong pattern. In the last column the
limit of 1 is gone: on rock the amount is right (0.43 against 0.41 m) and it looks like rubble, with none of the lidar's ledges and joints.

**On soil the noise should be weaker. On rock it is far too weak, and more noise is not the cure**: the difference belongs to `ledges`, `slabs`, `crests`, `chutes`.
This agrees with band-30-10 on its steep tiles (today 1.5 to 1.7 times too rough), most of which are soil at slopes of 0.6 to 0.8. Its proposed
g = clamp(0.10 + 0.55 slope, 0.10, 0.55) is right there and loses rock over a slope of 0.85.

## 4. Test

`rustc --edition 2024 --test band_10_3.rs`: the law against the test windows (20%), the noise of today against them, landforms and noise adding up in power,
no jump in the law. Three wrong copies (law 25% higher, noise 20% higher, amounts subtracted instead of powers) each fail a test. The 20%
was set after seeing both halves.

- **Neighbours.** One line with band-3-1 (numbers above). Double counting: inside the lidar this file adds nothing; outside, `left` uses band-30-10's rule that powers add.
- **Mean height and mean colour**: nothing here adds height or colour by itself, so both are kept by construction, not by a test.

## Limits

- Nothing was rendered in the app. `today` is a rebuild of the noise with other seeds, checked only against the engine's formula and its calibrated RMS.
- Slope outside the lidar comes from 30 m radar and is lower than lidar slope on steep ground, so `target` will come out too small on cliffs. Not measured.
- Colour: 34 windows, two flights; no rock test ground in the 2018 flight.

## Tried

- **Bumps** (one hashed bump per 8 m cell, heavy-tailed heights): all numbers within 20% of the test windows, and the hillshade showed separate round
  pimples. Rejected. `/home/roman/stw-swarm-scratch/live6/band-10-3-01.jpg`; code in `c9dc88e14`.
- **Two octaves of gradient noise in patches**: numbers met except under 3.2 m, and the patches read as islands of gravel on smooth ground, on rock too. Rejected
  (`band-10-3-02.jpg`). Real relief here is continuous, with sharp steps. Both pictures show today's noise at 0.71 of its true strength (next line).
- **A mistake, corrected:** commits before the last one rebuilt today's noise 1.41 times too weak (unit gradients divided by the engine's 0.305 instead of
  0.216) and said it was right on soil. It is too strong there.
