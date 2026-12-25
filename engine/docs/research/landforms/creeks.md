# Mountain creeks, 32 m down to 0.5 m

form-creeks, 2026-12-25. Code: `layers/terrain/src/landforms/creeks.rs`. Measuring tool: `layers/terrain/tools/creek_stats.py`.
M = measured here from lidar, R = read in a source I opened, D = derived, E = estimate.

## What was there
- `water-rivers` bakes the line, width, depth, slope, bed class and a step counter (`step_cyc`) of 155,467 segments. It draws water on whatever ground is there.
- `bedform.slang` (swarm/water-snow) puts pools, lips and foam on that counter, in the water only. The ground had no step, no pool and no bank.
- `terrain/tests/channel_bed.rs` only measures: terrain does not carve anything. At level 18 the ground stands 2.1 m above the water at the median (task terrain-0036).
- `canyon` and `scout-riparian` shape no ground. Riparian bank heights (1.2 to 4.2 m above the water, 5 to 10 m out) agree with the sections below.

## Measured (M)
101,510 stations 1 m apart on the lidar-snapped creeks inside three 1 m tiles and two 0.5 m tiles, each snapped to the lowest line within 4 m, cut into windows of 64 m. Split by 1 km square, (E + N) % 3 == 0 is test. The coarse surface is a 16 m Gaussian of the lidar (the spread of 32 m cells joined linearly) and is taken from both sides before any relief is compared. Medians, test windows:

| Class (slope, width, windows) | Coarse ground over the water, m | Height over the water at 2 / 4 / 8 / 16 m, m | Fall per metre, quantiles .25 / .5 / .95 | Slope in the 16 m strip, .5 / .9, degrees | Relief octaves 1 / 2 / 4 / 8 m, m |
|---|---|---|---|---|---|
| Step-pool (.041, 7.5 m, 48) | 2.77 | .13 / .63 / 1.87 / 3.33 | .015 / .034 / .115 | 12.7 / 28.1 | .16 / .30 / .59 / .30 |
| Step-pool (.059, 2.5 m, 26) | 2.13 | .29 / .67 / 1.01 / 1.93 | .025 / .053 / .171 | 10.3 / 20.9 | .12 / .22 / .35 / .24 |
| Cascade (.149, 2.6 m, 90) | 4.55 | .37 / 1.06 / 2.26 / 5.10 | .075 / .130 / .337 | 19.5 / 36.5 | .19 / .37 / .66 / .44 |
| Plane bed (.023, 8.3 m, 32) | 2.11 | .09 / .56 / 1.59 / 2.42 | .005 / .020 / .071 | 10.5 / 25.8 | .14 / .26 / .48 / .19 |
| Pool-riffle (.012, 7.2 m, 19) | 1.58 | .11 / .55 / .97 / 1.36 | -.001 / .009 / .046 | 7.8 / 22.7 | .12 / .20 / .44 / .22 |

- **Falls are uneven at every slope.** Half of a step-pool reach falls less than 0.83 of its mean slope and 5% falls 3 times as fast.
- **A flat strip begins about 8 m from the middle of a 7 m creek, 2 to 2.5 m above the water** (fit windows: 1.97, 2.69, 2.90, 3.01 m at 8, 12, 16, 24 m). Cascades have none: a V to the hillside.
- **The lidar shows low water.** Ground at the baked June water's edge stands about 0.5 m above the lidar's water on 7 m creeks and 0.15 m on 2.6 m creeks. The baked water surface is the lidar's, the baked width is June's: the two do not belong together. `stage` (0.85 of the depth over a lip) closes this, 0.42 m and 0.18 m (D).
- **Limits.** The lowest slopes and the rises in the fall (5% of metres "rise" 1 to 4 cm) are survey noise. The 7 m classes come from few creeks, mostly Big Cottonwood; its valley part (E 431 to 432 km) is walled and dredged in places, and a road runs beside it in the canyon.

## The law
- Steps lose the fall at lips and pools keep little of it. Height H, spacing L, slope S: Abrahams and others (1995) propose S <= H/L <= 2S, mean 1.5 S (R, in [Lenzi 2001](https://wpg.forestry.oregonstate.edu/sites/default/files/seminars/Lenzi%202001.pdf), ESPL 26, 991 to 1008, eq. 1 and 2; I did not open Abrahams).
- Rio Cordon, Italy (R, Lenzi tables III and IV): steps .42 to 1.93 m high, 2.3 to 11 m apart, creek 4.7 to 8.2 m wide, slope .05 to .22. Before the 1994 flood H/L = 1.30 S, after it .79 S. So the ratio is a habit, not a law.
- Spacing is the product's own (1 to 2 widths for steps, 6 for riffles), so foam and step stay together. With it the generator's beds have H/L = 1.83 S and 1.73 S.
- **`bedform.slang` cuts step-pools too deep.** Its amplitude 1.1 gave H/L = 2.8 S here. 0.5 is used (D). The water shader should follow.
- Stone size: the fit of bind-sorting to 33 Idaho creeks, .096 (area in square miles)^.365 slope^.40 m, held in 2 to 21 cm (read in its note, not refitted). The product does not carry the area, so it comes from the width: width = 1.1 km2^.43, my fit by eye to four gauged creeks of research 10 (8.7 m at 130 km2, 7.0 at 71, 5.4 at 56, 4.4 at 22; Red Butte, 2.9 m at 19, falls 26% below) (E). Red Butte gets 4.6 cm; 1.2 to 7.5 cm is measured (scout-riparian, table 3.1 of the 2010 plan).

## Generator
`creek(site, channel, seed)` gives the ground, the water surface and the depth. `Channel` is what `river_surface.slang` already finds for a pixel, plus the coarse ground above the water here (`over`) and on the line (`fill`).
- **Water:** nested units of 1, 2, 4 and 8 steps, with the big lip of each group on one of its small ones. A unit keeps part of the slope and drops the rest at its lip. The shares sum to .94, so the water falls everywhere by construction. Riffles, 6 widths apart, also get cobble ribs at 1/8 of that.
- **Bed:** parabola, pool a third of the way down each unit, leaning to alternate banks. Pools lie below the water, so the bed may rise and the water does not.
- **Bank:** the coarse level's fill is cut away over 7 to 32 m, steep on one side where it lies back on the other, flat at bank height .56 half widths, a bar on the shallow side.
- **Survey pages:** with 1 m lidar `fill` is near zero, and trough, strip and bank roughness vanish by themselves. Only bed, steps and a 1 m join at the edge remain.

## Test windows
Margins, fixed before the first comparison: octaves inside the middle half of the lidar windows; slopes within 5 degrees (8 at .99); section within .35 m or a fifth. 100 of 115 numbers pass. First run 93, then 101; 100 after changes made for the picture. All tuning used fit windows and pictures, but I saw the list of misses between rounds, so the test windows are no longer fully blind. The 15 misses:
- Relief at 8 m too low in all five classes: .177 (lidar's middle half starts at .233), .160 (.176), .314 (.318), .147 (.171), .128 (.181).
- Banks of 7 m creeks too high at 6 and 8 m by .10 to .19 m beyond the margin; step-pool slope .9 quantile 35.0 against 28.1 degrees. Narrow step-pool too low at 16 m (1.46 against 1.93 m); cascade slope .9 quantile 29.4 against 36.5.
- Water octaves at 8 and 16 m: pool-riffle .021 and .023 (.025), cascade .085 at 16 m (.100).
- **Point by point nothing is gained:** against the lidar on three real places the rms is 1.47, 1.32 and 1.96 m with the creek and 1.48, 1.34 and 1.96 m without. It looks like a creek; it is not this creek.

## Mean
Bed, steps and banks alone keep a cell's mean within 6 cm; `settled` brings that under 1.5 cm without touching the water. Cutting 2.5 m of fill lowers the cell by .9 to 1.1 m, which cannot be zero: the coarse level is wrong there, not the creek. The valley line belongs in level 18.

## Tried
- Trough width from the median section alone: relief at 8 m three times too low. Real creeks lean on one valley side, so one bank is now steep where the other lies back.
- Bank shape asking how far along the creek it is: numbers fine, picture scratched by lines on the inside of every bend, where the nearest point jumps. Only the first 2.5 m may ask now.
- One reach for every bank: a visible outline 25 m from the water. The reach now varies and the strip fades before it.
- Amplitudes 1.1 and .75 for steps and cascades: H/L 2.8 S.

## Next
Bank height from the trough's depth instead of from the width: the pool-riffle test windows have a shallower trough (1.58 m) and lower banks. Needs new test windows.
