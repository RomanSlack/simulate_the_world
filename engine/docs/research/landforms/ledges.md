# Ledges and cliff bands on bedded rock

2026-12-25, form-ledges. Code: `layers/terrain/src/landforms/ledges.rs` (hash stream 3 x 256).
Picture: `~/stw-swarm-scratch/live6/form-ledges-01.jpg` (32 m means, with ledges, lidar; same sun).

## Process
Hard beds stand up as risers, weak ones lie back as treads. Joints break the hard bed into blocks, and the
rubble rests on the tread. [Glade, Anderson and Tucker 2017](https://doi.org/10.1130/G38665.1) describe blocks
released from resistant layers over softer rock, with block size and spacing setting the slope (I read the
abstract only). My law: between two bedding planes the coarse fall is kept, but moved into a riser. Treads keep
a slope of at least 0.58 (30 degrees). A face along the beds is never cut by them and stays a slab.

## Measured (1 m lidar less a smooth surface through its 32 m means; slope over 37 degrees)
- **Slabs are real.** Olympus, E 432-438 N 4500-4504 km, 64 m windows, FIT squares, bare rock 0.4 to 0.6: RMS slope
  along the fall 0.29 where the face is near the beds (sine of the angle under 0.5), 0.42 at 0.5 to 0.75, 0.58 above.
- **Relief grows with bare rock** (share of ground over 42 degrees), power 1.04, and with that sine, power 0.53.
  The fit explains 45% of the variance (30% in the tile to the south), so single windows differ a lot.
- **The bed attitude shows in the ledges alone.** Steepness against position across the beds, 611 attitudes tried:
  south face of Olympus (433_4499) best at 42 toward 340, with 52.7 toward 340 ranked 7th. Cascade Mountain above
  Provo (447_4453): 18 toward 350. East Olympus (435_4501) prefers 78 to 90 toward 320: joints or ribs, not the beds.
- **Ledges are short.** The 4 to 16 m riser pattern loses its likeness after 6 m along the fall and 8 to 10 m along
  the contour. Ledges are not contour lines.
- **Treads** are not level: a tenth of ledgy ground is under 30 degrees, half under 41, a tenth over 65.

## The missing near-vertical ground
Lidar drops or smooths near-vertical rock. In windows of 38 to 46 degrees the change of slope along the fall is not
too low (0.46 against 0.34 per m across, 433480 4499520), so I tuned there only. Steeper ground gets the same law
instead of the lidar's lower numbers. Risers stop at 79 degrees, because a height field cannot hold more.

## Result against TEST squares
128 m windows, beds cut squarely, slope 41.9, rock 0.47, 74 windows. "Owed" is the lidar less what slabs have
too (in quadrature, in proportion to rock): ribs and gullies must bring that part.

| | lidar | owed | ledges |
|---|---|---|---|
| RMS slope along the fall | 0.79 | 0.73 | 0.61 |
| octaves 2-4, 4-8, 8-16, 16-32 m, RMS m | 0.56 0.97 1.53 1.99 | 0.49 0.84 1.30 1.67 | 0.41 0.68 1.02 1.34 |
| slope p10 p25 p50 p75 p90 p99 | 30 35 41 54 65 78 | | 23 34 42 49 60 73 |
| likeness at 2 4 6 8 m along the fall | .76 .34 .06 -.06 | | .70 .18 -.13 -.21 |
| the same along the contour | .82 .48 .19 .03 | | .84 .54 .30 .15 |
| slab, RMS slope along the fall | 0.50 | | 0.42 |

Margins were set first: 35% (FIT and TEST medians differ by that), 6 degrees, 0.15.
**Not blind:** I saw these TEST medians while tuning, so they are no longer an independent check.

**One check on ground I had never looked at** (TEST squares of E 440-450 N 4490-4500, high Wasatch, 396 random windows, 8 with
rock 0.4 to 0.6 and slope 38 to 46; rock kind and beds not known): RMS slope along the fall 0.38, octaves 0.32 0.57 0.93 1.31 m.
Ledges alone give 0.61 and 0.41 0.68 1.02 1.34. So the strength fits Olympus and is about 1.6 times too much there, if that rock were
called Quartzite. Eight windows of unknown rock do not settle it. A strength per formation would.

**Misses:** (1) the flattest tenth is 6.4 degrees too flat; (2) likeness along the fall is 0.15 to 0.19 too low at
4 to 8 m: my ledges are too evenly spaced; (3) relief is 16 to 22% under what is owed. The tests hold (1) and (2) at
their present size. (4) On real skewed cells bind-seams' checker finds one fault: a cell mean off by 0.076 m
at 0.50 m rms (limit 10%). `zero_mean` takes 64 samples, too few for sharp stairs.
No tears: the largest step over 2 cm is 0.28 m. Same bits at -O0 and -O3.

## Limits
- One attitude per kind of rock. Limestone 18 toward 350 holds for Cascade Mountain only. Shale is an estimate.
  Granite answers 0: form-slabs has it.
- form-ribs finds planes at 65 toward 340 and 80 toward 100 for ribs on quartzite. rock-tintic wants 47 for drawing the
  Tintic. I kept 52.7, the value the cracks and blocks use. `joint_net` (e762fd250) has the same attitude, but its
  hashes and spacings differ: a drawn crack is parallel to a ledge, not on it.
- At 1.2 m samples beds under about 2.5 m fade out. The 0.8 m set shows only at 0.2 m samples.
- Cost, counted from the code: 61 hashes and up to 70 square roots per sample, up to 4 times that within 15 m of a
  level-14 edge, and 65 samples per call of `relief`. Meant for generated pages, not for a shader per vertex.

## Tried
- Even sawtooth per bed, bricks 2.6 beds long: right numbers, looked like a contour map. Dropped.
- Outcrops by noise, riser place and strength per brick, frayed edges: reads as rock. Kept.
- Each set cut into the ground the last one left: 2.1 m steps within 2 cm, dotted edges. Replaced by adding the sets.
- Treads held at 29 degrees with the old strength: relief fell by 40%. Strength raised, treads eased.
- Thinner sets (30, 11, 4.2 m): likeness along the fall worse. Now 36, 16, 6, 2.2, 0.8 m.
- Risers up to 80 degrees: tears of 0.44 m on 60 degree ground. Back to 79 with wider joints.
- Beds hard or weak along their whole length: likeness along the fall unchanged (.18 -.12 -.20). At 1.5 times the strength
  relief is too low (0.51), at 2.2 times slabs get too rough (0.56) and 0.35 m tears appear. Reverted.
