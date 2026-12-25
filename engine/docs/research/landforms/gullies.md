# Gullies and ravines

2026-12-25, form-gullies. Code: `layers/terrain/src/landforms/gullies.rs` (tests inside), measuring:
`layers/terrain/tools/landform_gullies.py` (finds and cuts windows) and `tools/gullies_harness.rs` (same numbers for
lidar and generator). Each number is marked: measured (ran on lidar here), read, or estimate.

## What the lidar says (1 m, Wasatch, all on what is left after the 32 m block means, interpolated)

"Gully slope" is the slope of that rest across the fall beyond the slope along it, both rms over a 4 m lag. It is 0 for
roughness that looks the same in all directions, so it separates gullies from stones, ledges and creep.

1. **The bend of the hill decides, not its slope** (measured, 42 random `fit` windows of 256 m, 32 m cells on 20 to 48
   degrees, eighths by `hypot(curv across, twist)`):

   | bend, 1/m | 0.002 | 0.0035 | 0.0047 | 0.0062 | 0.0083 | 0.0108 | 0.0158 | 0.0248 |
   |---|---|---|---|---|---|---|---|---|
   | gully slope | 0.033 | 0.074 | 0.073 | 0.098 | 0.118 | 0.155 | 0.237 | 0.236 |

   Crests and hollows are alike (-0.017: 0.219, +0.015: 0.228). Where the 32 m surface is a plane, the lidar is quiet.
2. **Slope:** none under 0.3 (17 degrees), then 0.081 at 0.43, about 0.11 from 0.53 to 0.71, 0.244 at 0.95 (part of that is
   the bend). Over 1.1 (48 degrees) relief along the fall is larger than across it: ledges, not gullies.
3. **Water:** from 5 to 129 cells of 32 m above, the 8 m band grows from 0.059 to 0.093, about the fourth root of the run
   (34,882 `fit` cells). Below 5 cells there is no trend and no visible threshold at which gullies begin.
4. **Shape** (12 windows picked for their gullies, 6 of them `test`): one valley deeper than 0.25 m per 25 to 45 m across
   the fall, median depth 1.8 to 6 m, walls straight (height half way to the crest 0.36 to 0.50 of the crest: V is 0.5, U 0.25),
   crests at least as sharp as beds. Junction angle over 8 m: median 18 to 27 degrees, quartiles 8 to 45.
5. **Size:** gully slope per band falls quickly below 10 m. At a 1 to 2 m lag quiet ground has none. So there are no gullies
   finer than about 5 m in this lidar, and the generator stops there.

## The law

- Spacing comes from soil creep against water. Perron, Kirchner and Dietrich 2009
  ([doi](https://doi.org/10.1038/nature08174), abstract and summaries read, not the paper): spacing is proportional to the length at
  which both work equally fast, 30 to 300 m at their sites. Ours, 25 to 45 m, is at the short end.
- Junction angle: arccos(slope of the main valley / slope of the side valley), Howard's model as given by
  [Pelletier et al. 2025](https://esurf.copernicus.org/articles/13/219/2025/) (read in a summary of the page): 15 to 25 degrees on
  piedmont deposits, 35 to 45 on bedrock. The generator does not set an angle: a small gully runs down the fall of the surface that the
  larger ones have cut, which is the same geometry.

## The generator

Closed form, no iteration. Four levels (17 to 20), waves of 38, 19, 10 and 5 m. In each level 3 x 3 stamps each hold a plane
wave across the fall with hashed place, phase and spacing. Cosine and sine are summed and normalised, so waves join instead of
fading. The gradient of each level is added before the next one, so smaller gullies turn down the walls of the larger. This is the
idea of clayjohn's 2018 erosion shader, which Johansen explains as
[Phacelle noise](https://blog.runevision.com/2026/01/); written new here, no code taken.
New here: depth from the bend of the hill (table above), stamps that bend with the hill's second derivatives, profile near a triangle.
Fall-off where the hill turns within one gully keeps ribs from damming hollows. No floats decide anything.

Cost: 36 hashes (72 pcg4d rounds), 36 sin/cos and up to 45 square roots per call; 1.9 to 3.0 us on a busy pod core (ran three times), so at or over form-sum's 2 us; quiet ground returns at once.

## Result

| 42 random windows, held-out `test` km | lidar | ours |
|---|---|---|
| slope p10 p50 p90 p99, degrees | 23.4 32.8 43.2 55.0 | 22.9 32.4 40.7 47.1 |
| relief of the 1, 2, 4, 8, 16 m octaves, m | 0.18 0.32 0.54 0.80 1.16 | 0.08 0.16 0.28 0.42 0.43 |
| gully slope of 32 m cells, p50 p75 p90 | 0.047 0.120 0.182 | 0.057 0.096 0.142 |
| valleys over 0.25 m deep per 100 m | 2.7 | 2.0 |
| ground that ponds, % / deepest pit, mean of windows, m | 0.056 / 0.13 | 0.079 / 0.18 |

On the middle 160 m of each window, window by window: r = 0.40 over all 42 (mean 0.071 in the lidar, 0.094 here), r = 0.56 over the 36
with a median slope under 40 degrees (0.065 and 0.080). In five of those 36 the lidar has more relief along the fall than across it (steps,
roads or slides, a guess), which gullies cannot give; without them r = 0.82 (0.088 and 0.081). That last number leaves windows out by
their answer, so do not quote it alone. On the six steeper windows relief follows joints and ledges.

**Misses.** On the six test windows picked for their gullies ours reach 0.185 against 0.324. Half of the relief is not gully
and is missing on purpose (creep, ribs, ledges, scree). The 16 m octave is at 37%. Ravines still pinch at both ends instead of
widening down the fall, and the look is still a little combed; beds have no steps. Headcuts are not modelled.
Never uphill holds only nearly: see ponds. Not compared side by side with scout-landform's step, nor with the 0.5 m lidar.

form-gullies-b2 judged an earlier commit (d1e862ccd) against its hashed tree on 26 test windows and prefers these waves. From its note, not run
here: channels that join 0.59 lidar, 0.47 waves, 0.57 tree; junction angle 22, 33 and 23 degrees; spacing 39, 31 and 22 m. So too few of ours
join, and at too wide an angle.

## Tried

- Same strength everywhere (a1 to a4): right junctions, but fur over the whole hill. Rejected by eye.
- Stands chosen by hash: right amount of relief, wrong places: islands of gullies on smooth slopes. Replaced by the bend law.
- Turning each stamp by the full half-way direction: fewer dams, but folds like dough. A quarter of the way: straighter, a third fewer ponds.
- Shrinking stamps where the fall turns: more ponds (0.33% against 0.24%). Dropped.
- Locking the first wave to the survey's hollows by the sign of the curvature: every cell gets a mean, and taking it out leaves
  a dot per cell. Locking to the axis (zero gradient along the strongest curvature): cusps at saddles, ponds 0.10% against 0.014%. Both
  dropped. An axis found once per page, not per point, is the way to try next.
- Five levels down to 2.4 m: combed hair (check-looks saw it blind). Four.
