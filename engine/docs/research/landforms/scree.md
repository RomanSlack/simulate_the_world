# Scree sheets, 32 m to 0.5 m

2026-12-25, lane form-scree. Code: `layers/terrain/src/landforms/scree.rs`, hash stream 6 x 256.
Picture: `form-scree-01.jpg` (scratch folder of the lead): lidar, generator, generator with a quarter of bare rock.

## Where
Open slopes of loose stones, 30 to 38 degrees, outside the cones. `weight` needs slope over 29 degrees (half at 31) and a supply:
rock above, broken rock in the slope, or the alpine zone over 2,700 to 3,000 m (estimate). Where both apply it shares with `taluscones`:
the two weights add up to 1 on steep ground, and gully lines belong to neither. Broken rock (0.05 to 0.45) stays here: thin cover with
steps looking through.

## Measured (ran)
1 m USGS lidar 2020, tile x44y450, Wasatch crest between Lake Blanche and Mount Superior. Windows of 64 m, over 2,600 m high, plane slope 30 to 38
degrees, ground over 48 degrees above them, under 0.3 % of the window over 50 degrees. 380 windows: 250 fit, 130 test (split of `landform_stats.py`).
Every window lost the same smooth surface first: its 32 m block means, interpolated. Not checked one by one for scree: some hold grass or shrubs,
some are parts of cones. Neighbouring windows are not independent, and fit and test squares lie side by side.

| Median (quartiles) of 130 test windows | Lidar | Generator, 96 places | |
|---|---|---|---|
| Relief, 1 m against 2 m blocks, m | 0.083 (0.068 to 0.097) | 0.084 | ok |
| 2 against 4 m | 0.143 (0.117 to 0.174) | 0.150 | ok |
| 4 against 8 m | 0.235 (0.189 to 0.305) | 0.242 | ok |
| 8 against 16 m | 0.378 (0.298 to 0.505) | 0.353 | ok |
| 16 against 32 m | 0.527 (0.387 to 0.828) | 0.315 | **40 % low** |
| Slope on a 33 degree plane, quantiles 0.1 / 0.5 / 0.9 | 29.6 / 33.6 / 38.0 | 29.5 / 33.4 / 37.3 | ok |
| Same, 0.99 | 42.7 | 41.0 | **1.6 degrees low** |
| Height change over 8 m, along the fall over across it | 0.67 (0.55 to 0.85) | 0.66 | ok |
| Gradient along over across, waves of 3 / 6 / 12 / 24 m | 1.03 / 0.93 / 0.76 / 0.63 | 0.87 / 0.78 / 0.64 / 0.61 | 16 % too streaky up to 12 m |
| Share of the relief that is stripes 56 m long | 0.50 | 0.42 | near |

- Relief grows with wavelength to the power 0.7 and does not depend on slope between 30 and 38 degrees (correlation under 0.06). Rough
  windows are rough in all octaves (correlation of the logarithms 0.8 to 0.99): one roughness per place, spread (sd of the logarithm) 0.3 to 0.6.
- The dominant form is not the lobe but the straight track down the fall: troughs 3 to 6 m wide, 0.2 to 0.5 m deep, some with levees.
  Read off 5 windows. Fronts facing down are a little steeper than backs (skewness of the fall, waves under 8 m: -0.27 fit, -0.35 test). The generator reaches only -0.10: **its lobe fronts are too blunt**.
- 0.5 m lidar 2013, five fit windows on tile 435 4501 (2,320 to 2,470 m): relief at 0.5 m is 0.54 to 0.60 of that at 1 m. Generator 0.56.

## Law
Scree stands near its angle of repose, so what moves runs straight down. Dry flows on a rough plane keep a constant width, leave a levee on
each side and end in a rounded front ([Felix and Thomas 2004](https://arxiv.org/abs/cond-mat/0312541), read, sections I to III: glass beads, 25 to 30 degrees).
Their levees keep the same width whatever the width of the flow; the channel's share of the levee height falls as the slope steepens. That is
the shape of `track` and of the lobes. Sizes come from the lidar, not from the beads. Not read (blocked): Francou and Mante 1990, Conway and others 2010.
Stone sizes: Sundial numbers of `talus-fans.md`, constants of `bind-sorting`. Stripes: 0.07 to 0.31 m there, here a factor of 1 to 2.4.

## Estimates
Sheet thickness 0.15 to 1.2 m; one lobe per 2.5 cells of 8 m; rock steps 0.2 to 0.75 m high, tilted up to 35 degrees; supply limits in `weight`.
No bare-rock measurement was made: the third row of the picture has no lidar partner.

## Cost
Per `raw` call: 63 hashes (28 noise, 8 roughness, 27 features), about 20 square roots, 1 exp; `relief` adds 1 pow and is 65 raw calls.
Take the mean once per cell. To save: level 24 and 23 of `LUMPS` (8 hashes), then the stone runs (9).

## Inside the lidar
`HALF` = 80 m is a level-19 page (rule of `held.rs`). Where the survey is real it must be 3 m, else tracks are drawn twice: needs a field in `Site`.

## Margins
Octaves 15 %, slopes 1.5 degrees, zero mean 0.02 m + 10 % of the rms (the margin of `landform-contract`; I first wrote 0.03 m flat, which failed
by 0.01). The two bold misses carry their own wider bounds in the test, marked as known misses: they hold the state, they are not a pass.
The test windows were looked at three times while tuning (medians within 5 % of the fit windows), so they are not untouched.
Each of the six kinds of test was seen to fail on a broken copy, except `no_jumps` and `cover_and_stones`, which failed on real faults or not at all.

## Tried
- Noise only, self-similar: octaves right, looks like gravel. Reverted.
- 32 m noise strong enough for the 16 m octave: cell means up to 4.8 m, and the zero-mean bump drew dots 32 m apart. Reverted.
- Broad one-sided ridges 25 m wide: same dots. Kept instead: a ridge between two hollows whose mean across the fall is zero.
- Lobes with tall sharp fronts, for the steepest hundredth: looked like stamped bricks. Reverted.
- Rock steps as plain boxes: doorsteps in a grid. Kept: tilted, edges bent by the 8 m and 4 m noise (no extra hash).
- Next: a steeper but irregular lobe front. And 16 to 32 m relief belongs to the coarse level; a level-17 mean instead of level 18 would let it in.
