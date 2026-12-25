# Where rock, soil, grass and brush begin inside a coarse cell

bind-edges, 2026-12-25. Code: `layers/terrain/src/landforms/edges.rs` (`split`). Extends ADR 0172, adds no rule for how much there is of anything.

**Result.** Given the shares of level-18 cells and their refined heights, `split` says what covers each 1.1 m place. The mean over the cell is the coarse share to 2e-6. On a window of Olympus it was never fitted on, it moves bare rock to steep places as the photo does:

| Steeper than the 33 m around, sine | places | bare, photo | bare, split |
|---|---|---|---|
| under -0.1 | 40,100 | -0.061 | -0.036 |
| -0.1 to 0.03 | 112,128 | -0.039 | -0.032 |
| 0.03 to 0.1 | 41,364 | +0.010 | -0.007 |
| 0.1 to 0.2 | 35,229 | +0.109 | +0.101 |
| 0.2 to 0.3 | 9,793 | +0.241 | +0.204 |
| over 0.3 | 504 | +0.415 | +0.237 |

Numbers are the shift against the cell's own share of bare ground.

## What the survey says (measured)

Input: the two 1 m windows of scout-coverpattern (Olympus, Red Butte; 2013 lidar and NEON ground, NAIP August 2018), 32 m blocks, dark pixels left out. Classes: bare (NDVI under 0.10; "rock" if rough over 0.25 m, else "soil"), dry grass, low green under 1.5 m, brush and trees.

1. **Only one side of the relief matters.** Ground more than 0.1 steeper than its block, and crests more than 0.3 m above the 3 m around, gain bare rock. Treads, gentle ground and hollows of 3 m and 10 m lie within 0.06 of the block's mean, whatever their depth. So "grass in the hollows" is weak here; "rock on the risers" is strong.
2. **It is rock that follows relief, not bare soil.** At Red Butte (1% rock, 6% soil) steeper places gain no bare ground: -0.006 at the steepest.
3. **Wetness says little inside a cell.** 4 to 16 times the draining area goes with 0.03 less bare ground. It was left out: wetness belongs in the coarse shares, where ADR 0172 has it.
4. **Relief explains little of the whole pattern:** 3.6% of the deviance inside blocks on the fitted half of Olympus, 1.5% on the other half, 0.2% at Red Butte. The rest is noise to us, and the function draws it as ragged patches.
5. **Borders are sharp but ragged.** 80 to 20% width, 25/50/75%:

| | across a 9 m strip | along one line |
|---|---|---|
| Bare, Olympus | 1.4 / 4.7 / 16.6 m | 0.8 / 0.8 / 12.5 m |
| Bare, Red Butte | 1.4 / 3.3 / 12.5 m | 0.8 / 0.8 / 0.8 m |
| Brush, both (scout-coverpattern) | 1.4 / 4.7 / 12.5 m | |
| `split`, even ground, half and half | 2.2 / 4.7 / 16.6 m | 0.8 / 0.8 / 4.7 m |

0.8 m is the limit of the image: a real border may be sharper.

## How it works

`share_k = softmax((ln a_k + W_k . terms + o_k + noise_k) * SHARP + c_k * inside)`

- `a`: coarse shares, blended through the cells' corners, so neighbours join. `inside` is 0 at the cell's edge.
- `o`: two rounds of balancing that keep the running mean over 33 m at `a`, whatever the relief.
- `W`: fitted by maximum likelihood (one offset per block and class) on the west half of the Olympus crop, then times 0.75, because the east half answered about that much weaker.
- `noise`: SD 1.28 per cover, which turns the fitted odds into places (derived: the spread of a Gumbel variable). Octaves of 18 to 1.1 m, each 0.6 of the longer one, and `SHARP` 8: both chosen to match the border widths.
- `c`: solved per cell by Newton on a convex function. What rounding leaves is moved between covers, so the mean is exact and no share is negative.

Cost: 6 us per place for a region of 8 x 8 cells, rim of 2 cells included, on a busy pod core; the rim weighs less in larger regions. 25 noise hashes per place. A page of 128 x 128 places: about 0.1 s of one core.

## Limits

- "Rock" against "soil" is split by roughness, so soil's strong dislike of crests is partly by definition.
- A photo is off by up to about 1 m from the lidar and worse on cliffs. That weakens the measured link: real risers may be barer than this.
- The 0.75 came from both halves of the crop. The table above is from a third window (columns 1840 and up) that took part in nothing, but it is the same mountain.
- Where a cell has none of a cover and its neighbour much, the border follows the cell's edge (a faint 32 m box can remain). Exact shares force it. Smoother coarse shares cure it, not this function.
- Clumps of 16 m and more are too rare when every cell has the same share (4% of the variance against about 17% for real brush).
- Low shrub and brush weights are small and not well settled: brush is +0.02 to +0.04 on steeper places at Red Butte and the function gives it less.
- Ground more than 0.3 steeper than its surroundings is too green (+0.24 for +0.42): the terms stop where the fit had too little ground.
- Real bare ground in that window has wider borders (22 m) than `split` gives (6.6 m), because its outcrops are larger than the noise.
- Not rendered, not in a build. No reader has a cover channel in the pages yet: that is a new contract and needs an ADR.

## Repeat it

`tools/cover_edges_bins.py` (tables), `cover_edges_fit.py`, `cover_edges_fit2.py DIR [edges.rs]` (fit, or judge the shipped weights), `cover_edges_border.py` (widths), `cover_edges_real.py` (third window, picture). They need `pack_olympus.npz` and `pack_redbutte.npz` of scout-coverpattern, which are only on pod 5 in `/root/scout-coverpattern`.

## Tried

- Linear terms in slope, hollow and area: 3.7% on Olympus, worse than nothing at Red Butte (-0.4%). Dropped for one-sided terms.
- Octaves of equal strength: borders of 22 m, salt and pepper. Dropped.
- All octaves on the cell's own lattice: the noise goes flat along every cell edge. Each octave now has its own shift.
- Full weights of the west half: risers 1.35 times too bare on the east half (+0.28 for +0.21). Hence 0.75.
- One offset per cell alone, zero on the cell's edges: rock on 40% of the rims and 19% of the middles, a 32 m quilt that the test of steps did not see. Dividing by the local mean of each cover's odds: 22% and 29%. Two rounds of balancing over 33 m: 26% and 27%. Kept, with a test.
