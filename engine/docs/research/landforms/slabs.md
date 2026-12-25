# Granite slabs with sheeting joints

2026-12-25, form-slabs. Code: `layers/terrain/src/landforms/slabs.rs`, hash stream 9 x 256.
Each number below is marked measured, read, or estimate.

## What the lidar shows (measured)

Little Cottonwood granite, USGS 1 m lidar of 2020 (`USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20`, UTM 12N),
hillshades lit along the slope. Smooth panels 15 to 50 m wide lie beside each other, with steps of 0.5 to
4 m between them. Most edges follow one leaning direction (up to the right on the north wall), a second
set cuts across, and a few thin straight clefts cross whole panels. Some panels are broken into
small parallel steps, most are not. The even, finely grained slopes between the outcrops are brush and
soil, not slabs: a first automatic choice by smoothness picked mostly those, so the windows were chosen
by eye from hillshades, before the generator existed.

64 m windows. Relief is what is left after taking away the surface through the 32 m block means
(Catmull-Rom between them, block means kept), so the tilt of the ground is not in it. "Quiet" is the rms
distance of a 4 x 4 m patch from its best plane, along the normal.

| Window (E, N), use | Slope 10 / 50 / 90 / 99%, degrees | Relief at 1, 2, 4, 8, 16 m, m | Quiet 10 / 50 / 90%, cm | Patches within 4 cm |
|---|---|---|---|---|
| 435556 4492166, fit | 32 / 41 / 53 / 73 | 0.31 0.55 0.84 1.40 1.23 | 1.9 / 6.5 / 21.9 | 0.30 |
| 435630 4492245, fit | 36 / 42 / 62 / 76 | 0.39 0.66 1.03 1.70 1.19 | 1.4 / 8.2 / 23.8 | 0.27 |
| 436132 4492582, fit | 29 / 38 / 46 / 58 | 0.21 0.42 0.72 1.17 1.97 | 1.9 / 4.2 / 12.2 | 0.46 |
| 436100 4492646, fit | 32 / 43 / 52 / 64 | 0.19 0.34 0.55 0.83 1.22 | 2.1 / 4.1 / 12.7 | 0.48 |
| 436060 4492640, fit | 29 / 40 / 51 / 63 | 0.25 0.45 0.75 1.09 1.59 | 2.5 / 6.8 / 19.2 | 0.26 |
| 435012 4490996, fit | 34 / 42 / 67 / 78 | 0.51 0.93 1.37 2.44 3.46 | 1.7 / 8.4 / 25.1 | 0.32 |
| 436164 4490580, held | 45 / 49 / 55 / 69 | 0.22 0.39 0.72 1.11 1.35 | 1.9 / 4.5 / 12.3 | 0.45 |
| 436150 4490450, held | 38 / 45 / 51 / 59 | 0.18 0.31 0.50 0.73 1.05 | 2.5 / 6.1 / 14.6 | 0.27 |
| 436140 4490156, held | 31 / 42 / 61 / 78 | 0.53 0.95 1.66 1.53 3.42 | 4.1 / 8.9 / 29.8 | 0.09 |
| 435945 4491915, held | 42 / 57 / 75 / 82 | 0.77 1.35 2.09 2.93 4.28 | 2.1 / 13.0 / 35.4 | 0.23 |

Windows 2 to 5 of the fit set overlap in part, so they are fewer than six independent places.

**Which way sheets end** (90 rocky fit windows, relief falling or rising over 3 m down the fall, along the normal):
steps over 0.5 m go both ways equally (0.16 of the ground falling, 0.17 rising on south faces). Steps over 2 m
mostly end downhill: 0.021 against 0.013 on south faces, 0.021 against 0.006 on north faces. So the large
plates lap over the next one down the fall, the small steps much less.

## The process

- **Sheets part where the ground is convex.** Sheeting joints need tension square to the surface. A convex
  surface under strong compression along it gives that, and it must beat the weight of the rock; hollow
  ground does not part. Read: [Physics Today on Martel's work at Half Dome](https://physicstoday.aip.org/news/explaining-sheeting-joints-on-yosemites-half-dome).
  It gives no numbers. `parting()` uses curvature x stress > weight across the slope with 10 MPa (estimate) and
  26.5 kN/m3, so the threshold is 0.0027 per m times the cosine of the slope (derived). Its range, 0.6 to 1.1, is an estimate.
- **Sheets thicken with depth.** Read: [Exfoliation joints and ice action](https://www.cambridge.org/core/journals/journal-of-glaciology/article/exfoliation-joints-and-ice-action/FFBADADB84C1279E64A52C62CCAB6868/core-reader):
  close together at the surface, wider apart below. The depths used here (0.30 m plus 0.32 of the depth) and the share of plates
  that lost 0, 1, 2 sheets are `rock-granite`'s, which cites a quarry at Crotch Island. I did not open that source.
- **Steep joints cut the sheets into plates.** Attitudes from `rock-granite`, measured in the same lidar: dip 77 toward 148, 66
  toward 21, 56 toward 263. `joint_net` (swarm/port-rock) has the Olympus quartzite frame, so it is not used here.
  Until granite has one shared joint frame, drawn cracks and these steps do not lie on the same planes.

## The generator

- Joint domains of about 70 m (level 17). In each, two joint sets cut plates of 27 x 46 m on average. A joint is a plane
  in space (`Site.elev` is used), so its trace bends with the ground.
- A plate has its own number of lost sheets, thickens down the fall and ends in a step. Ramps are 0.8 to 3.8 m wide.
- **A plate is a plane.** The survey's 32 m surface bends where the real rock is flat with a sharp break. The plate takes
  that bend out, up to about 2 m (estimate). This one step raised relief on the fit windows by 14% at 8 m
  and 16% at 16 m and lowered the quiet share from 0.41 to 0.35, the lidar's value. Noise would have done the opposite.
- A third of the plates carry small steps (4 x 13 m). Two thirds carry nothing.
- Clefts along the joints (up to 1.5 m deep, estimate) and grooves down the fall (4 to 20 cm, estimate).
- Every size is multiplied by `lacks(wave, half)` of `band-30-10`: inside the lidar the large plates vanish, since the survey has them.
- Weight: granite, bare rock share over 0.1 to 0.4, slope from 24 to 32 up to 58 to 67 degrees. Quartzite dip slopes are smooth
  because their beds lie in the slope: offered to `form-ledges`.

Cost, counted in the code, not timed: a typical `raw()` takes 38 `hash()`, 9 `exp`, 2 `sin`, about 9 square roots;
11 hashes more on broken plates, about 100 where two domains and two joints meet. `zero_mean` multiplies that by 65.

## Against the held lidar

Four windows, four addresses each, constants fitted on the fit windows only. Margins were fixed before the first comparison:
3 degrees, 5 at the 99% slope, a factor of 1.4 in relief, 0.12 in the quiet share.

| | Lidar | Generated | |
|---|---|---|---|
| Slope 10, 25, 50, 75, 90, 99%, degrees | 39.2 43.6 48.3 53.5 60.3 71.8 | 37.2 41.7 46.6 51.9 57.7 71.8 | inside |
| Relief at 1 and 2 m, m | 0.42 0.75 | 0.41 0.58 | inside |
| Relief at 4, 8, 16 m, m | 1.24 1.58 2.53 | 0.84 1.05 0.79 | **misses by 32, 33 and 69%** |
| Patches within 4 cm of a plane | 0.26 | 0.46 | **misses by 0.20: too quiet** |

The miss is an ignored test (`all_numbers_like_the_held_lidar`), the rest runs always. Two of the four held windows hold ribs and
corners beside the slab, which this generator does not make; that part belongs to `form-ribs` and `form-ledges`. I have not
measured how much of the gap that explains. Nothing below 1 m is checked: the lidar stops there.

## Tried

- 2026-12-25 00:26: round cells of 16 m with their own height (a Voronoi pattern along the joint directions). Reverted: looks like
  crazy paving, although the slope quantiles were fair.
- 00:28: joint planes with lapping sheets. Kept: reads as slabs.
- 00:31: plates 19 x 36 m with 3.6 m lap. Reverted: too many edges, 90% quiet value 33 cm against 19.
- 00:35: plates 27 x 46 m. Kept.
- 00:38: step ramps with a slope at the joint itself. Kept: before, every step was drawn as a double line.
- 00:43: plates as planes without a limit. Reverted: up to 4 m of relief at 8 m on a sharp rib.
- 00:45: the same with a 2 m limit. Kept.
- 00:49: small steps with a third of the lap. Kept: before, they looked like a comb.
- 01:00: plane limit 4 m, lap as before. Fit windows: relief at 4 and 8 m 0.87 and 1.22 (lidar 0.88 and 1.44, kept version
  0.78 and 1.07), but the 90% slope 3.1 degrees too steep instead of 2.0. Not taken.
- 01:02: plane limit 8 m, lap 2.0, tilt 0.6. Best on the fit windows (slopes within 2.5 degrees, relief 0.32 0.53 0.83 1.22 0.94) and
  worse on the held ones: 2 m relief 0.47 and the 90% slope 3.4 degrees low, six numbers outside instead of four. Reverted. The held windows
  bend less, so with a weak lap they get too few steps. This is the one time the held windows decided something: as a veto.

## Next

Plates that end where the survey's curvature is largest instead of at a hashed place: breaks and ribs would then sit where the
ground really turns, which is where the missing 8 to 16 m relief is likely to be (not tested).
