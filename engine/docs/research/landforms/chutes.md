# Avalanche chutes: scoured bed and runout

2026-12-25, form-chutes. Code: `layers/terrain/src/landforms/chutes.rs`. Hash stream 1024.
Lidar: USGS 3DEP 1 m, Utah Statewide North Central 2020, tiles x43y450 and x44y450. UTM 12 N.

## What the lidar shows (measured)

Little Cottonwood Canyon and the ridge north of it. Windows of 64 m, the best quadratic surface taken out, medians.
"Octave b" is the RMS between block means of side b and 2b metres.

| | windows | slope, degrees | octave 1 | 2 | 4 | 8 m |
|---|---|---|---|---|---|---|
| Bed, fit | 7 | 27 to 35 | 0.050 | 0.085 | 0.159 | 0.264 |
| Bed, test | 4 | 28 to 32 | 0.057 | 0.104 | 0.180 | 0.281 |
| Runout, fit | 9 | 10 to 21 | 0.143 | 0.255 | 0.412 | 0.521 |
| Runout, test | 11 | 9 to 19 | 0.107 | 0.185 | 0.303 | 0.409 |

- **Bed:** no steps, no gravel texture, only faint flutes down the fall. At 8 m lag the correlation is 0.85 along
  the fall and 0.33 across it. Most of these windows were found by a search for smooth hollows, so they say how
  smooth a scoured bed is, not how smooth every hollow is.
- **Hollows are not smooth as such.** Over 32 degrees, places bent by more than 0.006 per m across the fall are
  twice as rough as flat ones (octave 1: 0.22 against 0.10 m). Those are gullies in rock. Only 3 to 5% of the
  hollow cells pass as a scoured bed.
- **Runout:** winding channels with a levee on one or both sides, about 1 m of relief, 10 to 25 m apart (read off
  the hillshade), and lumps between them. Debris flows use the same cones. The lidar cannot say who built which ridge.
- **Trap:** some gully floors are mirror-smooth with a sharp edge, for example E 440408 N 4493096. That may be old avalanche
  snow or a filled gap in the survey. The other surveys here do not cover those places, so this is open. Do not fit to them.

## Process and sources (read)

- Chutes have "shallow open U-shaped cross profiles", a straight or slightly concave long profile and polished
  floors, made by repeated avalanches and not by running water. Most lie on 35 to 50 degrees, about 10 to 50 m wide
  and 150 to 700 m long: [Shimokawa 1980](https://www.jstage.jst.go.jp/article/grj1925/53/3/53_3_171/_article/-char/en).
  I read only the abstract page, through a summary. Its numbers are damaged by the scan, so take them as approximate.
- Levees "typically form on slopes flatter than 25" degrees; spacing 10 to 45 m, sidewalls 2 to 4 m high:
  [formation of levees during avalanche run-out, Journal of Glaciology](https://www.cambridge.org/core/product/EFA1068D3C0933395BC9A9ECE63042BA/core-reader).
  Those are walls of snow. That the debris ridges follow the same slope limit is my assumption; the fit windows agree with it.

## Generator

Stamps in 3 x 3 cells of levels 17 to 22, drawn out along the fall. `bed(s)` runs from 0 at a slope of 0.34 to 1 at 0.52.
- Bed: low ribs and flutes, 25 to 30 m apart and up to 110 m long, their section with mean zero; finer lumps get
  rounder and lower.
- Runout: a winding channel between two levees at two sizes, with mean zero across, and higher lumps.
- `loose`: what stands above the mean on the runout. `d50` 0.1 m. Both are estimates.
- Cost of `raw`: 54 hashes, 11 square roots at most, no trigonometry on the bed's fine levels. 1.9 us a call on pod 8
  at load 37, 3 to 4.5 us at load 110. `relief` alone calls it 65 times.

`weight`: gathering hollow (curvature across 0.001 to 0.013 per m, or 5,000 to 20,000 m2 above), slope 0.36 to 0.90,
cliffs above, above 1,700 to 2,200 m; for the runout slope 0.11 to 0.50 under cliffs, on water threads or less than
20 to 50 m above the channel. Aspect counts for 30% at most (estimate): smooth hollows are 0.54 of all facing north and
0.30 facing south, but the best known paths here face south. Land with weight over 0.4 is 4 to 21% smoother (octave 1)
than land of the same slope with weight under 0.05: the right sign, weak proof.

## Against the lidar

Ratio ours / lidar, octaves 1, 2, 4, 8 m, from the test in the file:

| | ratio | slope p50 | p90 | margin, set before |
|---|---|---|---|---|
| Bed, test | 0.93, 0.95, 0.97, 0.86 | 29.7 / 30.2 | 33.4 / 33.7 | 1.5 |
| Runout, test | 1.40, 1.33, 1.20, 0.98 | 17.4 / 15.7 | 27.0 / 23.5 | 1.6 |

The margins are the spread of the fit windows round their own median. **The runout is a pass inside a wide margin, not
a match: 20 to 40% too rough at 1 to 4 m on two of the cones.** Its test is only partly blind: the first constants
were 1.9 to 2.3 times too rough on seven test windows. More fit windows showed the cause (the bed began at too low a
slope), and the second set was fitted to those. On four windows not measured before it gives 1.09, 1.03, 0.95, 0.93;
two of these lie on a cone already used.

## Not done

- The U section itself. `Site` does not say where in the chute a place lies, so a 30 m wide chute that the 30 m
  data missed is not made; wide ones must come from the coarse surface. A distance to the chute's axis would allow it.
- Levees along the edge of the track, for the same reason.
- Under 2 m nothing was compared (1 m lidar). No engine picture.

## Tried

- Stamps from level 18 with one gain: bed 1.9 times too rough at 1 m and too short along the fall. Level 17 fixed both.
- Fine lumps drawn out like the flutes: numbers good, picture looked brushed. They are round now.
- Deep channels (2.6 m): octaves right, picture full of worms. Now 1.35 m and higher lumps.
- Runout only where `area` is large: red threads down the cones, nothing between them. Height above the channel fixed it.
