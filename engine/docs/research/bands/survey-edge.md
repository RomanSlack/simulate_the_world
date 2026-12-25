# The step at the edge of the lidar, seen from the review views

**Answer: under 1 pixel in every review view and along the Dive. Largest: 0.49 px (vv009). By the first lead's rule the terrain fix goes behind the rock tile fix.**

At 1920x1080 with each pose's vertical field of view. A side counts if the step is over 0.3 m somewhere on it.
"Largest step" and "pixels" use the finest ground (levels 20 to 26), whatever the engine draws at that distance, so they are upper bounds.

| Pose | Sides in the frame | Sides visible | Nearest visible (km) | Largest visible step (m) | Largest step (px) | Same at the level drawn (px) | If nothing hid them (px) |
|---|---|---|---|---|---|---|---|
| vv001 | 6 | 0 | - | - | - | - | 0.46 |
| vv009 | 20 | 4 | 10.1 | 1.97 | **0.49** | 0.43 | 0.59 |
| vv014 | 0 | 0 | - | - | - | - | - |
| owner | 28 | 7 | 17.8 | 2.03 | 0.17 | 0.001 | 0.20 |
| owner-ground | 0 | 0 | - | - | - | - | - |
| owner-lowsun | 22 | 4 | 18.1 | 1.35 | 0.10 | 0.000 | 0.17 |
| valley-trees | 6 | 0 | - | - | - | - | 0.12 |
| olympus-air | 8 | 0 | - | - | - | - | 0.25 |
| blanche | 20 | 5 | 11.2 | 2.09 | 0.27 | 0.001 | 0.27 |
| snow | 28 | 7 | 17.8 | 2.03 | 0.17 | 0.001 | 0.20 |
| Dive | 83 | 83 | 6.2 | 2.49 | 0.28 | 0.001 | 0.28 |

- Dive: 101 instants, every 0.25 s from 18 s (range 127 km) to the end; counts and steps are the largest at any instant. Its worst moment is 26.25 s, range 2.8 km. From 26.75 s on no side is visible. Before 18 s the eye is farther away and the step is below 0.006 px.
- At the size of the photo itself (1440 lines) vv009 has 0.65 px. vv001 (2112 lines) would have 0.90 px, but the hills hide all six sides.
- "Level drawn": cells of at most 4 px. From 11 km most ground is drawn at level 19, where both sides are the same data and the step is 1 cm at most.
- Trees and haze may hide some of these sides. That is not subtracted.

## How

- Sides: 282 of level-19 pages, as in `layers/terrain/tests/landform_border.rs` (bind-seams), read from the v4 pages. 83 of them have a step over 0.3 m.
- Step: measured per side, 512 points each. The engine's height function (Catmull-Rom and the noise octaves) is rebuilt in Python and evaluated from the page on either side.
- Visible: inside the frame, and a ray over the level-18 heights is clear, with 1 m of doubt counted as visible. The eye stands on the page heights, without the noise.
- Script: `pipeline/studies/band-100-30/survey_edge.py`.

## Checks

- On the 26 sides bind-seams measured, the script gives p95 1.13 and max 1.90 m at level 23. The Rust test gave 1.14 and 1.92 m.
- One side by hand, blanche: 11.16 km south, 0.56 km east, 0.61 km down is 11.19 km (script 11.20). 2.03 m / 11,199 m x 540 / tan 20 deg = 0.269 px (script 0.268).

## Limits

- Pixels are the height of the step only. A line can also show through shading or a change of texture at the edge. No picture was made, so this is not tested.
- In free flight the step does pass 1 px: the largest one (2.49 m) within about 3.7 km at a 40 degree view and 2.3 km at 60 degrees.
- Dive ranges between path keys are interpolated linearly in log range; the engine uses a smooth curve through the same keys.
