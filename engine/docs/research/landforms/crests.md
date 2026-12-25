# Ridge crests and saddles, 32 m to 2 m

2026-12-25, form-crests, hash stream 11. Code: `layers/terrain/src/landforms/crests.rs`. Measuring:
`layers/terrain/tools/crests_*.py`. Lidar: USGS 3DEP 1 m, tiles x43y450, x43y451, x44y450 (Wasatch).
"Fit" and "test" are kilometre squares as in `landform_stats.py`. Each number is marked measured (ran on the lidar),
derived or estimate.

## How much height a crest loses

The coarse surface is a spline that keeps every 32 m cell mean. A crest is where it is convex across a line.
624 crests of 128 m; the lidar crest is the highest point within 12 m to either side (measured, fit windows):

| Median flank slope | crests | lidar crest above the coarse one, m | drop below the crest at 1, 2, 4, 8, 12 m to the side, m | relief along the crest in the 1, 2, 4, 8, 16 m octaves, m rms |
|---|---|---|---|---|
| under 28 degrees | 277 | 1.0 | 0.07, 0.25, 0.73, 1.93, 3.35 | 0.085, 0.150, 0.258, 0.403, 0.595 |
| 28 to 36 | 97 | 2.9 | 0.19, 0.65, 1.89, 4.65, 7.47 | 0.165, 0.295, 0.502, 0.836, 1.080 |
| 36 to 45 | 70 | 5.0 | 0.30, 1.03, 2.87, 6.67, 10.39 | 0.226, 0.400, 0.670, 1.060, 1.429 |
| over 45 | 13 | 7.0 | 0.38, 1.36, 4.03, 9.82, 15.57 | 0.294, 0.518, 0.968, 1.546, 2.381 |

- A renderer that draws the cell means as points, not a mean-keeping spline, loses curvature x 32^2 / 24 more: 1.1 m at a
  curvature of 0.025 per m (derived).
- A 1.2 m cell loses about 0.1 m on a sharp crest, 0.02 m on a soft one (estimate, from the drop at 1 m).
- **Zero mean per cell gives the height back.** Lidar minus the spline has zero mean in every cell by construction: the crest gains, the
  flanks 12 to 24 m away pay (-0.7 m where the crest gains 2.0 m on average).

## What the lidar says against the brief

1. **Soil crests are not broad at this scale.** Under 28 degrees the ground has left the round top after about 4 m. What changes is the radius:
   it shrinks with the flank slope. That is the known law of soil hilltops: under slope-dependent creep, faster
   erosion makes side slopes planar and the convex zone "exceedingly narrow"
   ([Struble and Roering 2021](https://esurf.copernicus.org/articles/9/1279/2021/), read as a web page, not to the end).
2. **Notches are not more common than knobs.** Skewness along the crest is -0.3 to +0.4 in the fit windows. Relief grows 1.6 to 1.8 times per octave
   up to 8 m, so the skyline is smooth-stepped, not a saw.
3. **Saddles are hardly smoother.** Relief shorter than 17 m: 0.204 m in saddles against 0.219 m overall (soft), 0.635 against 0.690 m (36 to 45
   degrees). No separate saddle rule is built in.
4. **No lee side in the ground.** Drop at 12 m, east-north-east side over the other: 1.11, 1.18, 1.08 in the fit windows; 1.02, 0.74, 1.38 in the
   test windows. The signs disagree, so none is built in. A cornice is snow: it belongs to winter.

There is no rock map in these numbers: flank slope stands in for rock and soil.

## The generator

- **Where the crest is.** Coarse curvature fades with distance from the line, so gradient / curvature is too long. The fade is taken as
  linear and solved exactly. Flank slope is 14.5 m x curvature (32 m spline, measured). `Site::twist` is needed: without it the distance is wrong by 2 to 4 m
  (median) and 8 to 13 m (p90), measured.
- **Section.** The bent coarse section goes, two flanks with a hyperbolic top come: slope x sqrt(d^2 + r^2), r = 2.0 m / slope^0.8 (fitted),
  1.5 times that on shale (estimate). A wide shallow lobe takes the same area from the flanks: raw cell mean 0.18 m median, 1.1 m p95.
- **Skyline.** Four levels (16, 8, 4, 2 m) of blocks along the bedding strike (70.1 degrees, scout-fracture) and square to it,
  sharp edged on rock, soft on soil. Near the line a block is as high as at the crest: a notch cuts through the ridge.
  The same blocks shift the line sideways.
- Cost: 36 hashes, 36 exponentials, about 6 square roots, 1.2 us a call on the loaded pod, near nothing off crests. No stones, no debris.

## Test

In the file, a straight ridge against the crests of the test windows (112, 33 and 19 crests). Margins were set before the first run: 30% on the section, 40% on the
skyline octaves. It failed about ten times before it passed. The rounding law was last changed after I had seen
it miss on soft test crests; the fit crests have the same section (0.25 and 0.27 m at 2 m), but it is not a blind pass.

| Flank slope | drop at 2, 4, 8, 12 m: made | lidar, test | along 1, 2, 4, 8 m octaves: made | lidar, test |
|---|---|---|---|---|
| 0.36 | 0.20, 0.69, 2.00, 3.38 | 0.27, 0.76, 2.00, 3.45 | 0.074, 0.135, 0.232, 0.327 | 0.100, 0.181, 0.334, 0.490 |
| 0.70 | 0.59, 1.84, 4.68, 7.42 | 0.75, 2.15, 5.06, 7.88 | 0.161, 0.286, 0.483, 0.644 | 0.203, 0.352, 0.587, 0.944 |
| 1.00 | 1.02, 2.97, 7.15, 11.09 | 1.02, 2.88, 6.95, 10.93 | 0.230, 0.410, 0.695, 0.919 | 0.235, 0.400, 0.723, 1.059 |

Laid on the coarse surface of 40 real test crests (`crests_check.sh test`): height gained 0.88 m against 0.89 m on soft crests; 1.53 / 1.54, 1.89 / 2.32 and
3.27 / 5.34 m with rising curvature. The landform contract of bind-seams passes.

**On radar pages** (where form-sum uses the landforms). Stand-in: the coarse surface blurred until half the power is left at 80 m (band-30-10's
measurement of the real pages; the Gaussian form is an estimate). Crest curvature falls to 0.76 of the lidar means, so the flank slope is read with `SEEN` = 58 m instead
of 47 (fitted on fit windows). `RADAR=1 crests_check.sh test`, 40 test crests:

| Curvature x 32 m | drop at 1, 2, 4, 8, 12 m: made | lidar | crest above the radar surface: made | lidar |
|---|---|---|---|---|
| 0.5 to 0.7 | 0.05, 0.16, 0.53, 1.47, 2.36 | 0.06, 0.20, 0.55, 1.44, 2.54 | 0.8 | 1.8 |
| 0.7 to 0.9 | 0.08, 0.28, 0.92, 2.69, 4.45 | 0.08, 0.30, 0.90, 2.31, 4.03 | 1.9 | 3.0 |
| 0.9 to 1.2 | 0.12, 0.40, 1.22, 3.17, 5.03 | 0.14, 0.49, 1.40, 3.39, 5.63 | 1.9 | 4.4 |

**The missing 1 to 2.5 m cannot come from any landform with zero mean:** the radar page is that much too low over whole cells at a crest (and, by the same
blur, too high in valleys). The cure belongs to the page: subtract s^2 / 2 times its Laplacian, s about 10.6 m, so 56 m2 x curvature, 1.8 m at
0.031 per m (derived, not tried; it also sharpens the radar's noise, so it needs a limit).

The table above this one, on lidar means, was made with `SEEN` = 47.

**Misses.** The sharpest crests (6 test crests) gain 39% too little and their section is 36% too flat at 2 m. Octaves of 2 to 8 m on real crests of middle curvature are up to 50%
(on radar surfaces up to 85%) too rough. The 32 m octave along the crest is about 40 to 60% low: a zero mean per cell forbids most of it. Slope quantiles of whole windows were
not compared: the flanks belong to other lanes.

## Tried

1. Parabola of fixed width 15 m, gradient / curvature as distance, blocks at 2.6 m: skyline 1.5 times too rough, raw cell means 2 to 3 m. Dropped.
2. Side lobe added: cell means down to 0.2 m. Kept.
3. Curvature from the spline itself: it jumps at cell edges and drew a square grid. **The numbers looked right, the hillshade showed it.** Now sampled
   as form-place does. Part of the earlier "good" skyline roughness had been this grid.
4. Blocks free on both sides of the line: the top was pitted. Now a notch cuts through.
5. Rounding radius 2.3 / slope^1.2: soft crests 30 to 50% too flat at 2 m. Now 2.0 / slope^0.8.
