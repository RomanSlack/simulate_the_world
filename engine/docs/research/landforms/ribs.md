# Ribs and buttresses on rock faces

Lane form-ribs, 2026-12-25. Code: `layers/terrain/src/landforms/ribs.rs` (hash stream 2 x 256).

**Answer:** ribs on the quartzite of Mount Olympus are not a landform between gullies. Rib and gully are the two signs of one thing, blocks between two plane sets of the rock. So `ribs.rs` draws blocks, with both signs. On other rock it draws nothing, because no plane pair was shown there.

## Measured on the lidar

1 m lidar, 256 m windows, 32 m block means interpolated and taken out, ground over 45 degrees. UTM 12 N, window centres:

- fit: E435082 N4501078, E434506 N4500886, E436618 N4500310
- test: E434890 N4501462, E435466 N4500310
- fresh, opened only after the generator was finished: E434506 N4501270, E434122 N4501078, E434698 N4501846

**Direction of the lines** (mean cosine of twice the angle between a line and a trace; 1 is exact). In brackets the same planes turned to ten other azimuths.

| Band | Windows | 65/340 and 90/107.9 | beds 52.7/340.1 and 90/107.9 | down the fall |
|---|---|---|---|---|
| 8 m | test | 0.85 (0.39) | 0.58 (0.45) | -0.21 |
| 16 m | test | 0.88 (0.39) | 0.56 (0.46) | -0.28 |
| 8 m | fresh | 0.76 (0.43) | 0.69 (0.40) | not measured |
| 16 m | fresh | 0.83 (0.42) | 0.79 (0.39) | not measured |

90/107.9 is joint set B of the drawn cracks (`geology`, `joint_net`). 65/340 was fitted on a 5 by 10 degree grid. Whether it is the bedding seen steeper, or another set, is open: on the fresh windows the mapped beds do almost as well.

- **Crest and hollow mirror each other.** Skewness across the fall at 2 m is 0.02 on average over ten windows (spread 0.25), and rib and gully lines are equally long: median about 1.2 times the band, a tenth reach about 3 times.
- **Not pleated cloth:** relief along the fall over relief across it is 0.8 to 1.4 at 1 m, mean about 1.1.
- **Water does not set the relief:** rms of the 16 m band is 2.07, 1.99, 1.91, 1.53, 1.84 m for fifths of the run above, from 16 to 1160 m.
- **Granite is not shown.** A pair fitted on three windows at E443 to 444 km, N4493 km scored 0.46 and 0.28 on three test windows; turned pairs score 0.5.
- **Buttresses that widen to a foot: not measured,** so not claimed.

## Generator

Slabs between the 65/340 planes, each cut on its own by set B, so a rib stops or steps where its neighbour goes on. A hash per block says how far it stands out and how it leans. Five sizes, 12 to 0.55 m, each in patches. Relief is scaled by `lacks` (band-30-10); `HALF_WAVE` is a constant 80 m until `Site` has the field.

Cost, counted from the code: about 70 hashes per call away from the 512 m home edges, twice that on an edge and four times in a corner; no search over cells.

## Against the lidar

Relief per octave (m) and slope quantiles (degrees), mean of three seeds. Lidar / ribs.

| Window | 2 to 4 m | 4 to 8 m | 8 to 16 m | 16 to 32 m | p50 | p90 |
|---|---|---|---|---|---|---|
| test E434890 | 0.72 / 0.70 | 1.28 / 1.13 | 2.11 / 1.69 | 3.00 / 2.31 | 58.4 / 54.0 | 69.2 / 67.8 |
| test E435466 | 0.75 / 0.69 | 1.30 / 1.11 | 2.08 / 1.65 | 3.23 / 2.30 | 51.1 / 48.0 | 69.7 / 67.3 |
| fresh E434506 | 0.45 / 0.45 | 0.76 / 0.74 | 1.36 / 1.15 | 1.67 / 1.70 | 48.5 / 48.5 | 62.4 / 62.3 |
| fresh E434122 | 0.56 / 0.76 | 0.95 / 1.19 | 1.46 / 1.75 | 2.03 / 2.26 | 39.4 / 46.5 | 65.9 / 68.7 |
| fresh E434698 | 0.47 / 0.58 | 0.85 / 0.96 | 1.32 / 1.53 | 1.86 / 2.34 | 46.1 / 47.2 | 63.2 / 65.0 |

Margins set before the first look: 25% and 4 degrees. Inside: 7 of 8 octaves and 3 of 4 slopes on the test windows, 9 of 12 and 5 of 6 on the fresh ones. **The test windows are not blind:** after their first look the bend, the block length and the gains were changed, for faults also seen on the fit windows. The fresh ones are.

**Ribs alone or with the neighbours** (final version, one seed, mean of the two test windows, ground over 45 degrees):

| | Lidar | Ribs alone | 0.85 ribs + 0.35 ledges + 0.2 gullies |
|---|---|---|---|
| height difference across the fall at 1, 4, 16 m | 1.03, 3.41, 7.51 | 1.06, 3.36, 6.30 | 0.98, 3.06, 5.55 |
| along over across at 1, 4, 16 m | 1.12, 1.07, 1.02 | 1.10, 0.96, 0.92 | 1.17, 0.99, 0.95 |
| slope p50, p90 | 58.9, 70.8 | 60.4, 70.8 | 59.6, 71.5 |
| kurtosis of curvature at 4 m | 4.0 | 15.5 | 11.7 |

Adding the other two brings nothing on bare quartzite, except a little less spikiness. Ledges and gullies here are their working copies of 00:23.

## Misses

- Relief sits in too few places: kurtosis of curvature at 4 m is 15.5, the lidar's 4.0.
- Up to 0.25 m of mean is left in a level-18 cell (relief 1.3 to 2.0 m rms). The 64 points of `site::zero_mean` are too few for blocks 28 m long. `landform-contract` fails on this rule only.
- The longest octave is 23% and 29% low on the two test windows.
- Clean dip slabs (E434698, north of E434506) come out too rough and streaky. Fading where the ground lies along the beds is the next step.
- On the south-east face (fit window E436618) long parallel bars remain, and it is about 40% too rough at 2 to 4 m.
- The tests put rock where the 32 m ground is steep, not where the geology map has it.
- Nothing has been seen in the engine.

## Tried

- Even blocks, long along set B: numbers near, hillshade was pleated cloth.
- Patches and uneven offsets: cloth gone, bars left.
- Largest slabs 22 m: a dot in the middle of every 32 m cell, from taking the mean out. Now 12 m.
- Planes bent by 6 m: wavy like fur. Now 2.5 m.
- Blocks 1.25 times as long as thick: lines ran along set B, 25 degrees off the lidar's. Three times: right direction, but bars. Now 2.3.
