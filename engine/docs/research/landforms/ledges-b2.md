# Ledges as placed joint blocks: the rival of `ledges.rs`

2026-12-25, form-ledges-b2. Code: `layers/terrain/src/landforms/ledges_b2.rs` (hash stream 44 x 256).
Picture: `~/stw-swarm-scratch/live6/form-ledges-b2-02.jpg` (lidar, first, b2; same sun).

**Verdict: a draw in relief, so `ledges.rs` stays.** b2 has the better pattern; the first has the better
slopes, passes more of the shared contract and costs about half as much.

## Representation
`ledges.rs` moves the coarse fall between bedding planes into risers. b2 moves nothing: each cell of levels 17 to 21
(about 64 to 4 m) holds one or two steps, each a block above the riser and the niche of a fallen block below it, as
one shape turned about the riser. Long side along the trace of the beds on the ground, ends at its own two joints,
top flatter than the slope. Smaller steps fade on the tops of larger ones. Bed attitudes are those of `ledges.rs`.

## Measured, both on the same surfaces
1 m lidar less the quadratic spline through its 32 m means; the same surface goes under both generators.
Errors: mean |ln ratio| of six numbers (RMS slope along and across the fall, octaves 2 to 32 m); mean difference of the
likeness of the riser pattern at 2, 4, 8, 12 m along and across; mean difference of slope p10 to p99, degrees.

| | relief first / b2 | likeness first / b2 | slopes first / b2 |
|---|---|---|---|
| 10 TEST entries (3 groups of 7 windows, 3 named, 4 pictures) | 0.31 / 0.28 | 0.143 / 0.100 | 3.1 / 3.7 |
| 12 random TEST windows in the high Wasatch, drawn once with seed 4401 | 0.09 / 0.10 | 0.135 / 0.106 | 2.5 / 5.2 |

The first row is not blind: I looked at those windows, and at the two drawn at random (435648 4500704 and
435520 4500192), while tuning. The second row is blind for b2. Medians there: lidar fall 0.73, across 0.52, octaves
0.48 0.85 1.35 2.14; first 0.72 0.51, 0.48 0.80 1.19 1.55; b2 0.71 0.55, 0.51 0.81 1.22 1.60. The rock there was called
quartzite for both; its map unit was not checked.

By eye (mine, no blind critic): on the two random faces b2's ledges end at joints like the lidar's and show no pleats
down the fall. On the Olympus gully face and on Cascade Mountain b2 looks like roof shingles; neither looks like the lidar there.

## Misses of b2
1. The flattest tenth is 10 degrees too flat on an even slope (20 against 30; first: 23) and 12.5 on the blind windows.
   My limit was 6. The test holds the miss at its present size.
2. One cell of 12 keeps a mean of 0.153 m; my limit was 0.15. Also held, not solved.
3. Shared contract: 4 FAILS. Steps of 1.0 cm over 2.3 mm (limit 0.3 cm); 0.10 to 0.12 m change for 0.001 in the
   gradient or in `rock` (limit 0.05). The direction is taken from the gradient at every point, not once per block.
4. Cost: 1.6 to 2.2 times the first (3.4 against 2.1 us per call on a busy pod 8); form-sum's limit is about 2 us.
   Per call 63 block hashes and 12 noise hashes.
5. Attitudes come from `ledges.rs`, not from `joint_net` (port-rock, e762fd250): not compared.

## Tried
- Lone blocks and lone niches: ledges read well, but 64 m blocks left a mean per cell, and its removal made round dark bumps. Pairs cured it.
- A fine noise mask on large blocks: its edge became a ragged cliff. Each block now has its own threshold in a slow field.
- Curvature across the fall to bare the ribs: steps at cell edges, because the test spline's curvature jumps there. Dropped.
- Smaller steps faded on larger tops, tops at 0.50 to 0.66 of the slope: p10 hardly moved, so its cause is elsewhere (not found).

## Next
Give `ledges.rs` what b2 does better: end each riser at joints with a pair of block and niche, at its 11 and 4.2 m beds.
