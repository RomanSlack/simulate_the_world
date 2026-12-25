# Alluvial fans, 32 m to 0.5 m

Lane `form-fans`, 2026-12-25. Code: `layers/terrain/src/landforms/fans.rs`. Stones, colours and fresh debris-flow sizes: `docs/research/rocks/alluvial-fan.md` (branch `swarm/rock-alluvial-fan`), not repeated here.
**M** measured here or by the source, **D** derived, **E** estimate.

## What the lidar shows (M)

UGRC 2013 bare earth, 0.5 m, UTM 12 N. Windows of 128 m, chosen on hillshades. The tiles hold roads, reservoirs, quarries, ditches and a trench: every window used is free of them.

| Window centre | Split | Fall, deg | What it is |
|---|---|---|---|
| 427720 4437640 | fit | 9.7 | lumpy fan head |
| 427620 4437280 | fit | 8.7 | smooth, one thin channel |
| 427470 4437130 | fit | 7.3 | swales |
| 427250 4437660 | fit | 5.1 | two cut channels |
| 427860 4438560 | fit | 8.5 | bar and swale |
| 427860 4438350 | fit | 9.5 | trunk channel |
| 421350 4463360 | test | 4.9 | trunk channel |
| 422300 4462750 | test | 4.8 | old smooth surface |
| 431560 4438240 | test | 7.7 | lumpy young lobe |
| 431560 4438400 | test | 7.1 | thin channels |
| 431230 4438670 | test | 9.6 | cut channels |

Left out for tracks or roads: 427230 4438430, 427330 4438520, 427800 4438670, 421680 4463140, 431860 4438650, 431300 4438270.

Relief below is what remains after a smooth surface with the same 32 m block means is taken off (cubic, corrected until the means agree). Medians over the windows:

| | Fit, 6 | Test, 5 | Generator, 20 patches at the test slopes |
|---|---|---|---|
| RMS relief, blocks 0.5 m | 0.021 | 0.021 | 0.019 |
| 1 m | 0.033 | 0.032 | 0.031 |
| 2 m | 0.061 | 0.054 | 0.058 |
| 4 m | 0.109 | 0.093 | 0.088 |
| 8 m | 0.168 | 0.145 | 0.147 |
| 16 m | 0.231 | 0.216 | **0.147** |
| Slope minus mean fall, p10 / p50 / p90 / p99, deg | -1.9 / 0.7 / 3.7 / 6.8 | -1.8 / 0.6 / 3.7 / 7.9 | -1.1 / 0.6 / **2.8** / 6.4 |

- Swales across the fall (fit): width at half depth 4 / 11 / 21 m, depth 0.14 / 0.41 / 1.27 m, spacing 16 / 30 / 47 m (10, 50, 90 %).
- Gradient across the fall is 1.6 times that along it. Mean wavelength 36 m across, 77 m along.
- **Fainter down the fan: weakly. Finer: not seen.** 637 windows of 64 m on four tiles: relief grows with slope to the power 0.21, 1.08, 0.93 and -0.09, correlation at most 0.43. Toe and head have the same mix of wavelengths. The code uses the power 0.5 and keeps the wavelengths. These windows were not cleaned of roads; medians were used.
- Young and old matter more than head and toe: relief at the same slope (4.8 and 4.9 degrees) differs five times between an old smooth surface and one with a trunk channel.

## Process and law

Debris flows build lobes with levees, water cuts channels into them, the active channel jumps and the old ones fill. Afterwards bars creep into swales and the ground smooths. [Frankel and Dolan 2007](https://calm.geo.berkeley.edu/ncalm/pdf/Frankel_Dolan_2007_JGR.pdf) (opened), Death Valley, table 1: relief of bar and swale 0.5 to 1.5 m in active channels, 0.5 to 1.25 m on the youngest abandoned surface, 0.25 to 0.75, then 0.1 to 0.5 m, none at about 70 ka; beyond that gullies roughen it again. Mean spread of slope in 5 m: 3.55 degrees active, 1.89 young, 0.71 at 70 ka. Our windows: 1.5 to 2.2 degrees (M).

## The generator

1. Streaks, 4 per cell and laid along the local fall, sum to a smooth field. Across the fall each is a bar between two swales with no net volume, so cell means stay small.
2. A channel is the floor of a swale (slope across nil, ground bending up on both sides), swayed by the next finer field. It is 0.15 to 0.85 m deep (D) and 9 to 6 m wide; fresh ones are deeper and narrower. What it cuts builds its levees.
3. A slow field with blunt lower ends lays young lobes: twice the fine relief (D, table 1 of the paper) and a levee of 0.11 m on the rim (E: soft old forms, fresh ones reach 0.9 m).
4. Bars of 16 m and lumps of 5 m, plus lumps of 1.4 m in `small`, which pages with 1.1 m cells cannot hold.

In a hollow of the coarser surface (curvature across over 0.003 per m) the lidar's swales are 0.79 m deep at the median against 0.41 m elsewhere (281 swales, fit windows, M): there channels count as fresh.

Cost of `raw`: 36 hash calls, 144 streaks without a branch (`port-soil`), 8 square roots, 6 exponentials; 2.3 to 2.9 us (3.1 to 4.1 before that change, same run) on a crowded pod core.

## Tests

Margins were set before the first run: 25 % in relief, 1 degree in slope, 2.5 at p99. The first run failed at p90 (+2.5 against +3.7). The fix was chosen on the fit windows (more relief along the fall); then all passed. Pools deeper than 5 cm: 0 % of six patches at 3, 5 and 8 degrees, lidar 0.09 %. The shared contract run (`tools/landform-contract`) finds no steps, jumps, face-edge or mean faults on 240 real places; its one complaint, that `relief` was not the mean-free `raw`, is mended. Each test was seen to fail on a wrong value (swales 1.7 times too high, channels 9 times too deep, mean left in, weight doubled).

## What misses

- Relief in 16 m blocks is 32 % low: the zero mean per 32 m cell takes it. The coarser level has to bring it.
- Channels are pieces of 60 to 200 m, not one line from the apex: a local rule does not know the apex. The trunk channel is the coarser level's.
- Streaks follow the gradient they are given. Where the 32 m surface has a knoll they swirl. A gradient smoothed over 40 m gives clean sheaves (seen on a 384 m window).
- `loose` and `d50` are not given: stone size is `sorting::fan(slope)` of `bind-sorting`.

## Tried

- Zero lines of the field as channels: always connected, but hairpins and egg-shaped lobes. Dropped.
- Streaks with net volume: after the mean was taken out, round dimples on the 32 m grid. Dropped.
- Level 17 streaks, 64 m long: channels too short. Now level 16, 100 m.
