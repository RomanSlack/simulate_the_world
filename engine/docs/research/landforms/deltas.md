# Deltas, spits and bars of Lake Bonneville

Lane `form-deltas`, 2026-12-25, hash stream 27. Code: `layers/terrain/src/landforms/deltas.rs`.
**M** measured here from USGS 1 m lidar, **R** read in a source, **D** derived, **E** estimate.

## What is there

- Flat top, steep front, then cut by the river as the lake fell. The Provo-level delta of Big Cottonwood Creek is at about 4820 ft (1469 m); its foresets dip up to 25 degrees; the lowest delta of Little Cottonwood Creek lies about 75 m below the highest Provo one [1] (R).
- Shoreline heights and their rebound are those of form-benches (`rebound`, copied so the file compiles alone).
- These big shapes are in the survey. Missing at 32 m: gullies side by side on fronts of silt and sand, and faint relief on the top.

## Windows

Untouched ground only, 192 x 192 m, UTM 12 N, chosen by eye on hillshades. Split by the rule (E_km + N_km) % 3 == 0 is test.

| Name | Place | Middle | Split |
|---|---|---|---|
| gulA, gulC, scarp | Sevier delta at Leamington | 387950 4379000; 385966 4378500; 387650 4376160 | fit |
| gulB, gulD | the same | 388200 4379100; 386579 4378770 | test |
| dellW, dellE | Dimple Dell, cut into Little Cottonwood's deposits | 431170 4490680; 431340 4490700 | fit |
| dell | the same | 430180 4490400 | test |
| barS | Stockton Bar, south side | 383400 4479980 | fit |
| spitW, spitE, barN | Stockton spit and bar | 384363 4479600; 384590 4479640; 383800 4480335 | test |
| tops | 384440 4479600 (test); 385900 4378880, 387900 4379190 (fit) | 96 to 128 m | both |

Looked at and **not used**: Big Cottonwood front (houses, a filled site), American Fork, Provo and Logan deltas (streets, a canal road along the bluff), South Weber (airfield, landslides), Point of the Mountain (pits), Brigham City (pits), Stockton east of 384.7 km (pits), farmed Leamington plain. The top of dellE has some graded ground.

## Numbers (M)

The smooth surface through the 32 m means (cubic B-spline) is taken off lidar and ours alike.

| | relief per octave, 2 to 32 m, m |
|---|---|
| gullied fronts, 32 m slope 6 to 10 degrees | 0.07 to 0.14, 0.13 to 0.26, 0.25 to 0.48, 0.39 to 0.78, 0.63 to 1.04 |
| plane gravel fronts, up to 40 degrees | 0.03 to 0.06, 0.05 to 0.09, 0.09 to 0.14, 0.16 to 0.21, 0.26 to 0.33 |
| tops | 0.012 to 0.026, 0.018 to 0.033, 0.025 to 0.052, 0.035 to 0.093, 0.05 to 0.13 |

1. **Gullies follow the wide fall, not the fall of the 32 m surface.** Relief across over along the fall is 2.14, 1.57, 1.84 against the ground smoothed with sigma 30 m, and only 1.28, 1.34, 1.54 against the 32 m surface (gulA, gulC, scarp).
2. **A front that is still steep at 100 m is plane.** Median wide slope 0.06 to 0.12 on the three gullied fit windows, 0.34 on the plane west wall of Dimple Dell, 0.18 on its half-cut east wall. Reading (E): gullies eat a front back; gravel drains, brush holds.
3. **Gravel spits and bars need almost nothing.** Their 25 to 90 % slope quantiles are within 3 degrees of the 32 m surface. What is left is the sharp lip.

## Generator

`raw_along(s, seed, wide)`: two sets of V beds between round spurs, 36 m and 18 m apart, down `wide` (the uphill gradient smoothed over about 100 m), depth 34 m times slope, at most 6.5 m, fading where the wide slope passes 0.14 to 0.25; and value noise at levels 18 to 22. `raw(s, seed)` is the same with the 32 m gradient, for as long as `Site` has no wide one. All sizes were fitted on the fit windows.
Cost: at most 38 hashes, 5 square roots, 18 sin_cos; 0.9 us a call (M, busy pod).
`weight`: lake beds 1, sand 0.6, alluvium 0.4 (E, fans own the rest), from 75 m below Provo up to the Bonneville shore, more than 4 to 12 m above the stream (E), inside the lake basin.

## Result

Margins fixed before the first run: a factor 1.6 per octave, 4 degrees at the 25 to 90 % slope quantiles, 8 at 99 %.

| Test window | slopes 50 / 90 / 99 %, lidar | ours | octaves, lidar | ours |
|---|---|---|---|---|
| gulB | 12.7 / 22.4 / 29.9 | 10.6 / 20.9 / 28.3 | .10 .19 .34 .57 .75 | .08 .15 .26 .44 **.43** |
| gulD | 14.1 / 26.7 / 34.5 | 13.2 / 23.2 / 31.6 | .14 .26 .48 .78 1.04 | .11 .22 .39 .61 .67 |
| dell | 14.3 / 28.1 / 36.9 | 16.2 / 25.2 / 29.1 | .09 .16 .26 .39 .53 | .07 .12 .22 .30 **.32** |

Bold misses: the 32 m octave is 1.8 and 1.6 times too low. Plane fronts pass every slope quantile, but their octaves are too low by 2.5 to 3.4 at 16 and 32 m (spitW also by 1.6 and 1.8 at 4 and 8 m). All 15 misses are named in the test (`KNOWN`); a new one fails it.
The test windows were not blind: I saw a first, unfitted run on them, and their picture. The windows dellW and dellE were added, and the plane-front rule fitted on them, after `dell` had come out up to 2.3 times too rough.
With `raw` alone (no wide gradient) the 16 m octave is 1.7 to 2.1 times too low on gulB and gulD and gullies cross each other.

In the hillshade (`form-deltas-01.jpg`, 32 m only | ours | lidar) gullied fronts read right, but beds are less sharp and heads less scalloped than the real ones. Short gullies remain at the lip and foot of plane fronts (dell, dellW): wrong.

## Tried

- 23 m and 10.5 m spacing: fine octaves up to 2 times too rough, long ones half. Reverted to 36 and 18 m.
- Gullies down the local 32 m fall: passed all fit numbers, looked like scratches and pleats. Replaced by the wide fall.
- 16 and 32 m noise on gravel fronts: passed the numbers, made lumps the lidar does not have. Taken out, so the numbers miss.
- Undoing the rounded lip from slope and curvature: correlation with the lidar 0.06 to 0.36 on gravel, about 0 or negative on gullies. Dropped.
- Front steepness from slope plus 15 m of curvature: 18 misses against 10. Dropped.

## Next

A wide gradient in `Site` (form-gullies and form-creep can use it too). Then sharper beds.

## Source

1. Scott, Shroba and McCoy 1982, field guide, [USGS OFR 82-845](https://pubs.usgs.gov/of/1982/0845/report.pdf), pages 32 to 49 of the file.
