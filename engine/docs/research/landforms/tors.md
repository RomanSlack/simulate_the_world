# Rock outcrops and small tors on soil slopes

2026-12-25, form-tors. Code: `layers/terrain/src/landforms/tors.rs` (hash stream 10 x 256), measuring: `layers/terrain/tools/tors_measure.py`.
Picture: `form-tors-01.jpg` in the lead's scratch folder (lidar beside its own 10 m Gaussian mean plus this generator).

## What the lidar shows (measured)

An outcrop here is a patch of 3 to 400 m2 over 0.3 m above a 6 m Gaussian mean of the ground, with a cell on it or its rim 15 degrees
steeper than the smoothed hill. The 0.5 m tiles (averaged to 1 m) gave 1,420 ha in "fit" squares and 565 ha in "test" squares.

| Slope of the smoothed hill, degrees | 0-10 | 10-20 | 20-30 | 30-40 | 40-50 | over 50 |
|---|---|---|---|---|---|---|
| Outcrops per hectare, fit | 0.9 | 1.0 | 0.6 | 0.9 | 4.6 | 3.6 |
| Outcrops per hectare, test | 0.7 | 1.2 | 0.8 | 1.3 | 4.1 | 4.9 |

- **Not a matter of crests.** Per hectare, fit / test: hollows 1.5 / 1.9, plain slopes 1.1 / 1.2, spurs 1.1 / 1.5, crests 0.7 / 1.0. The brief
  expected crests and spurs. The detector also counts some gully rims and road banks, so the figure for hollows is an upper bound.
- **Rare in most foothills:** three of five foothill squares have 0.1 to 0.2 per hectare. Where there are any, 128 m windows hold 2 to 7.
- **Rows.** They stand in broken rows along the trace of hard beds, at an angle to the contour (seen in the hillshades of
  438139 4428224, 438300 4428150, 433299 4499700, 433099 4499500). Rows lie about 12 to 50 m apart (read off the pictures).
- **Size** (90 outcrops, five fit windows): height over the 6 m mean 0.55 / 0.85 / 1.9 / 5.7 m at the 10, 50, 90, 99% quantiles,
  area 5 / 32 / 130 / 290 m2, length over width 1.3 / 1.7 / 3.0 (10, 50, 90%). The 6 m mean contains part of the outcrop, so true heights are larger.
- **Section along the fall** (mean of the 15 fit outcrops over 1.6 m): nearly flush uphill (0.8 m over the mean 6 m above the top, 1.3 m at the top),
  then down 2.4 m within 7 m on the downhill side. A step, not a dome.

## Process

[Strudley and others](https://serc.carleton.edu/vignettes/collection/37790.html) (opened): where the soil cover falls below a threshold, bare rock
weathers more slowly than covered rock beside it, so the cover goes to zero and the rock stays up. They found no difference in joint density
between tors and the floor between them, in arid granite. That explains why outcrops persist and are either bare or buried, but not rows. Rows along strike
need a difference between beds: that part is read from the lidar here, not taken from their paper.

## Generator

- A lattice turned to the strike by whole numbers (`10 i + j`, `3 j - i`), cells 25 x 22 m, one outcrop at most in each. Four rows in ten are a
  hard bed for 86 m along the strike and hold an outcrop in nine cells of ten; other cells in one of thirteen. Integers alone decide.
- Height: power law, median 3.0 m on hard beds, half of that elsewhere, drawn up to 3.5 m. Outline: ellipse along the trace of the beds on the ground,
  bent by noise. Top: flatter than the hill, so flush uphill and a step downhill. Blocks: 1.58 x 2.7 m, each with its own height and flat.
- The soil swells around the rock (0.4 of its height); an apron of fallen blocks lies below the lip (`loose` to 0.25 of the height, `d50` 0.12 m + 0.1 of the height: **estimates**).
- `rock` lifts outcrops out of the soil one after the other: none at 0, most of the hard beds' at 0.08, nearly all at 0.3 (**estimate**, set to the values of fields.md).

**Cost:** 1.1 us per call on a busy pod core (1 million calls, CPU time). No table, no search beyond 3 x 3 cells.

## Against the test windows

Generator on the plane of each window, three seeds, `rock` 0.15, 1 m grid, 128 m, over a 10 m Gaussian mean. Between outcrops the test adds the ground of other lanes:
noise with the relief of the quietest quarter of the same windows (0.070, 0.110, 0.157, 0.223 m). Margin: the range the four lidar windows span.

| | Generator | Lidar, four test windows |
|---|---|---|
| Slope p90 - p50, degrees | 8.4 | 7.3 to 9.7 |
| Slope p99 - p50, degrees | 22.3 | 20.6 to 27.3 |
| Relief at 1, 2, 4, 8 m, m | 0.154, 0.230, 0.336, 0.443 | 0.136-0.185, 0.224-0.325, 0.318-0.491, 0.390-0.606 |
| Patches per hectare | **9.6** | 3.1 to 7.3 |
| Share of ground over 0.3 m | **0.19** | 0.28 to 0.45 |

- **The last two miss** and are printed, not asserted. The lidar's share also counts spurs and gully rims.
- **Not a clean held-out test.** Sizes and odds were adjusted over eight runs while these numbers were on the screen, and the soil noise was added after the first four runs
  (without it p90 - p50 was 0.2 to 3.1 degrees and the relief about 20% lower). Four other test windows were measured afterwards; only one is a plain outcrop slope (433099 4499500):
  p90 - p50 8.9, p99 - p50 20.1, relief 0.137, 0.228, 0.341, 0.504 m. The generator is within 13% of each.
- Relief sits at the low end of the range in every octave.

## Where a height field stops

A triangle on a slope of angle t is stretched 1 / cos t: 2 times at 60 degrees, 2.9 at 70, 3.9 at 75, 5.8 at 80. The limit chosen here is 70 degrees for 99% of the ground, about 75 at single edges.
Measured on the generator: 69.8 degrees at p99 in the worst of six 40 m windows (10 cm samples); steepest triangle edge 71 degrees at 1.2 m cells (3.1 times) and 75.5 degrees at 0.5 m (4.0 times).
A step of height d cannot look steeper than atan(d / cell): 1.5 m is 51 degrees at 1.2 m cells and 72 at 0.5 m. So sharp risers need cells of 0.5 m, and
upright faces, overhangs and everything over 3.5 m need geometry. `outcrops()` lists each outcrop from the same integers, `offset()` gives its middle in metres.

## Limits

- One strike (dip 340.1) for all bedded rock. In the lidar rows run 40, 50, 120, 150 degrees from north in the four test windows, here about 70 to 100. Needs an attitude field.
- The lattice is true to the strike within 2 degrees from 37.7 to 45 N on cube face 4. Elsewhere rows run another way, still continuous.
- Blocks are not on the planes of `joint_net` (port-rock, e762fd250: 1.6 x 2.4 x 0.7 m at level 3). Sizes agree, positions do not: drawn cracks and these steps will cross.
- Granite gets scattered outcrops with the same blocks. No lidar window of granite tors was checked.
- Pinnacles are not drawn.

## Tried

- 12.6 x 22 m cells, median 0.85 m high: relief a third of the lidar's, looked like scattered bricks.
- Blocks of 3.2 x 5.4 m with 1.8 m steps: smooth slabs, lost the broken look.
- Even odds in every cell: evenly strewn, no rows. Rows of hard beds fixed it.
- Smoothstep between blocks: 72.8 degrees at p99. A nearly straight ramp: 70.2 at the same height.
- Blocks all of one size looked woven; pairing half of them helped.
