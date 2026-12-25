# Fault scarps (form-faults, hash stream 22)

Code: `layers/terrain/src/landforms/faults.rs`. Tools: `tools/faults/` (scan, fit, face, table, view).
Each number is marked **measured** (lidar, ran 2026-12-25), **read** (source opened), **derived** or **estimate**.

## Where scarps are
Traces: Utah Geological Survey "QuaternaryFaults" feature service, `FaultAge` "<15,000", with dip direction
(which side dropped) and mapping scale (Wasatch: 1:10,000; Salt Lake City section mostly 1:24,000).
Lidar: `/root/l6/lidar` on the pods, plus two public USGS tiles taken for natural ground
(`x43y441 UT_WasatchFault_L2_2013`, Nephi; `x44y443 UT_Wasatch_L5_2014`, Provo section).
Most of the Salt Lake City section is built over: roads run along the scarps and cut them. Numbers below come only from
stretches that look natural in the hillshade: Lower Bells Canyon moraine (432.4 to 432.8, 4490.2 to 4490.5 km), Little
Cottonwood mouth (432.6 to 432.9, 4492.3 to 4493.0), Nephi (430.0 to 431.2, 4407 to 4409). All three are `fit` squares.

## What the lidar shows (33 profiles, 8 m wide strips across the trace)
| | |
|---|---|
| The trace is drawn at the foot of the scarp | measured: median 0.6, 6.6 and 2.7 m from the foot in the three places |
| Height | measured: 4 to 36 m on till, delta and old fans |
| Steepest slope of the profile | measured: 0.6 to 1.1 (31 to 48 degrees), median about 0.8, for scarps over 12 m |
| Rounding of crest and foot | measured: standard deviation 3 to 8 m, medians 4.5, 7.7, 3.1 (poorly separated from the face angle) |
| Sag at the foot (graben without its own trace) | measured: none beyond 0.02 to 0.03 of the height. Antithetic scarps have their own traces, so nothing is invented |
| Along the face | measured: 0.2 to 0.3 m RMS, waves 19 to 29 m, deepest gully 0.4 to 0.7 m |

## Law
- Soil creep as diffusion rounds a scarp to an error function; the slope falls as offset / sqrt(4 pi k t)
  (Hanks, Bucknam, Lajoie, Wallace 1984, JGR 89, 5771, read). k = 1.1 m2 per 1,000 years on Bonneville shorelines (read there).
  Utah Geological Survey Special Study 121 (Hylland, read) lists 1.1 to 12.9: larger scarps give larger values, so the number
  is not a constant of the soil. We use the rounding measured here (k t = 8 m2) and not k.
- A face cannot stand steeper than the angle of repose for long, so tall scarps are a straight face with rounded ends.
- Offset = slip rate times age of the ground: 1.3 m per 1,000 years and the ages in `offset()` are estimates.

## Generator
Added height = (scarp as it stands) minus (the same scarp smeared like the page): both are a ramp smoothed by a Gaussian, in
closed form. The page's Gaussian comes from band-30-10's measured half-power wavelength (80 m outside the lidar: 10.6 m; 3 m
inside: 0.4 m, where the generator goes quiet by itself). Several lines add up. Gullies: one hash per level-19 cell.
Cost per call: the segments of the lines near the page (about 10 flops each), then 4 exp and 2 square roots per line within
90 m, and on a face 9 hashes. Nothing at all where no line is near.

## Taking the mean out per level-18 cell ruins it
A 20 m scarp sharpened from 30 m data moves the mean of the cells beside it by about 1 m. The bump that takes that out is 3.5
times as high in the middle of each cell, and the scarp becomes a row of buttons. Numbers below ("mean out").

## Test, margins set before looking (01:17)
Windows whose 1 km square is `test`: Little Cottonwood south (432500, 4491050, 384 m), Provo section at the mountain foot
(444640, 4428080, 320 m), Nephi north (430330, 4409230, 256 m); corner south-west, UTM 12 N. Coarse surface: the lidar smeared
by a Gaussian of 10.6 m (30 m radar page). Offsets are read from that coarse surface, never from the lidar. Ground: within 54 m of a trace.
Pass: slope quantiles 0.75 and 0.9 within 5 degrees of the lidar, 0.9 closer to it than the coarse surface is, and height error
(standard deviation against the lidar) not above the coarse surface's. 5 degrees is what a road cut or one gully moves in windows this small.

## Result (ran 01:20, looked at the test windows once)
Ground within 54 m of a trace. "Left in": the mean stays; "taken out": per level-18 cell, as `zero_mean` does.

| window | slope q0.75 / q0.9, lidar | coarse | left in | taken out | error to lidar: coarse / left in / taken out, m |
|---|---|---|---|---|---|
| Little Cottonwood south, **test** | 30.1 / 35.7 | 26.5 / 30.5 | 28.0 / 33.2 | 28.2 / 33.4 | 1.06 / 0.95 / 1.17 |
| Provo section, **test** | 33.4 / 40.5 | 29.7 / 34.5 | 30.2 / 36.4 | 30.1 / 36.2 | 1.22 / 1.14 / 1.20 |
| Lower Bells Canyon, fit | 27.8 / 37.4 | 23.4 / 27.5 | 25.5 / 33.2 | 26.6 / 32.1 | 1.34 / 0.83 / 1.26 |
| Little Cottonwood mouth, fit | 32.3 / 39.6 | 28.0 / 35.1 | 29.0 / 38.2 | 28.1 / 37.6 | 1.13 / 1.06 / 1.28 |
| Nephi, fit | 29.5 / 32.9 | 28.2 / 30.1 | 28.4 / 30.5 | 28.5 / 30.4 | 0.62 / 0.50 / 0.53 |

With the mean left in, both test windows pass all three margins. With the mean taken out, Little Cottonwood south fails the
error margin and the hillshade shows buttons in four of five windows. The third test window (Nephi north) has no trace younger
than 15,000 years and says nothing.

Misses: the added relief is only partly the missing relief (correlation 0.54 and 0.39 on the test windows). The gain in error is
small, 7 to 10%. The steepest ground stays 4 to 8 degrees too gentle (q0.99). Gullies on the face are weaker and fewer than at
Little Cottonwood mouth. Where a scarp crosses the side of a moraine its offset is read too large (Little Cottonwood south, top).
A short row of teeth shows at the lower left of Bells Canyon, cause not found (perhaps a line folded by the shift to the foot).
Not run: the shared contract runner on real, skewed cells (raw and weight are 0 without a trace, so it would say nothing).
The coarse surface is smeared lidar, not real Copernicus pages. Cost was counted, not timed.

## Tried
- Mean taken out per level-18 cell: buttons along the scarp, worse than no scarp in two of three early windows. Not usable.
- Face of 40 degrees (0.85) instead of 35: error up in all three fit windows (1.21 to 1.32, 1.02 to 1.05, 1.20 to 1.34 m). Reverted.
- Face of 31 degrees (0.60): Bells Canyon worse (1.03 to 1.17), others slightly better (1.07 to 1.03, 1.14 to 1.08). Not taken.
- Traces moved up to 12 m onto the foot the coarse surface shows: Bells Canyon 1.21 to 1.03 m, mouth 1.02 to 1.07. Kept.
- Offsets fitted with a bend at the foot, so that a mountain foot is not read as a scarp: Nephi 1.14 to 0.50 m, Bells Canyon
  1.03 to 0.83. Kept. Before it, Nephi was worse with scarps than without (0.60).
