# Gullies as a hashed tree, against phase-steered waves

2026-12-25, form-gullies-b2. Verdict: **form-gullies' waves (`gullies.rs`, d1e862ccd) are the better generator. Do not wire `gullies_b2.rs`.**

## Representation
One jittered node per 16, 8 and 4 m cell. Each node's channel runs to the neighbour node down the fall; the hash
spreads the choice between two of the eight directions so that the mean direction is right (after Rho8, cited from
memory). The valley is a rounded V on the distance to the nearest channel. Nine hashes and at most 32 segments per
level, three levels. The depth law (slope, run, bend) is form-gullies' fit, not measured again here.

## Result on 26 test windows (ran)
256 m windows of 1 m lidar: 24 test windows out of form-gullies' set and two drawn at random (434217,4506966 and
435177,4503350, seed 45). The same coarse surface (32 m means, cubic) is taken off lidar and both generators; raw x
weight, cell means out. `tools/gullies_b2_judge.py`, `tools/gullies_b2_lay.rs`.

| | Lidar | Waves (d1e862ccd) | Tree |
|---|---|---|---|
| Share of gullies that join another gully or a stream | 0.586 | 0.473 | 0.571 |
| Junction angle, median, degrees | 21.7 | 32.7 | 23.2 |
| Slope across over along the fall | 1.30 | 2.16 | 1.30 |
| Gully spacing, m | 39 | 31 | 22 |
| Spacing, median miss per window, octaves | | 0.26 | 0.78 |
| Spacing against run above: rank correlation | -0.07 | -0.02 | -0.45 |
| Gullies per 100 m | 2.30 | 2.15 | 3.43 |
| Slope quantiles, mean miss, degrees | | 2.6 | 3.0 |
| Deepest pit, mean over windows, m | 0.10 | 0.27 | 0.71 |
| Gullies that end in a pit | 91 of 2808 | 21 of 2460 | 228 of 2610 |
| `landform-contract` | | passes (its note, 2cf8431cd) | 7 faults |

The tree wins on joining, junction angle and evenness. It loses on spacing, on pits, on the contract, and clearly in
the hillshade: smooth soil slopes turn into a knitted cloth with rows along the grid. That decides it.
Spacing does not follow the run above in these windows even in the lidar (exponent 0.04), so that test separates
nothing here.

## Why the tree cannot simply be widened
- Spacing is tied to the cell: 16 m nodes give 16 m (plane) to 22 m. With 32 m nodes every level-18 cell has a mean of
  its own, and taking it out leaves a dome per cell (seen on planes and on lidar slopes).
- Eight directions stay visible: channels line up in rows wherever the fall is near an axis.
- "Joined by construction" holds only while the depth holds. On planes 0.70 of the channels join with even depth, 0.31
  with strong stands (depth range 1 to 19). Patchy depth cuts channels off, whatever draws them.

## Limits
- The join measure follows steepest descent on 1 m cells (60 m2 above, bed 0.12 m deep, given up after 10 m). It also
  counts rock steps in the lidar, so 0.586 is not a pure gully number.
- The tree was tuned on 12 fit windows, but its last change (milder stands, `twist`) came after I had seen a first test
  run. The reason was the plane test; still, 0.571 is not a clean held-out number (0.476 before).

## Tried
- 32 m nodes: domes per cell. Reverted; also at 0.4 of the depth.
- Two directions at half depth each while the choice changes: channels fade at nodes. Now the stronger keeps its depth.
- Fine levels steered by the fall of the coarse surface only, or half by the larger gullies: no difference in joins (0.47).
- Depth capped by the drop of the ground from node to node: share under water 0.3% to under 0.05%, relief a quarter lower.
- Milder stands: joins 0.476 to 0.571 on the test windows (with `twist` and `weight` added in the same step).
