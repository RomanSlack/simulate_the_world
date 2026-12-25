# Waterfalls, plunge pools and the gorge between them (form-falls, stream 29)

Code: `layers/terrain/src/landforms/falls.rs`, on top of `creeks.rs`. Tools: `layers/terrain/tools/fall_stats.py`
(lidar numbers, reads the stations of `creek_stats.py`), `falls_test.sh`, `falls_picture.py`.

## Measured (1 m lidar, 101,510 m of creek along the river product's lines, 155 falls)
A fall is a run steeper than 0.55 that loses 0.8 m or more: the rule of `water-rivers/src/falls.rs`.
96 m windows; `test` = 1 km squares with (E + N) % 3 == 0.

| slope of the reach | falls per 100 m, fit / test | share of the height lost at falls, fit / test | windows |
|---|---|---|---|
| 0.10 to 0.15 | 0.14 / 0.08 | 0.02 / 0.01 | 38 / 26 |
| 0.15 to 0.20 | 0.37 / 0.14 | 0.06 / 0.02 | 17 / 29 |
| 0.20 to 0.25 | 0.78 / 0.38 | 0.06 / 0.03 | 12 / 11 |
| 0.25 to 0.32 | 1.8 / 3.1 | 0.17 / 0.32 | 10 / 6 |
| 0.32 to 0.50 | 4.6 / 5.4 | 0.43 / 0.37 | 10 / 5 |

- Heights, test: quartiles 1.3, 1.9, 2.7 m, one in ten over 4.3 m, highest 9.5 m (fit: 21 m).
- Faces are steep cascades, not walls: the steepest metre falls 0.7, 0.8, 1.0 m (quartiles; 1 m lidar rounds a true lip).
- The channel is broad over the lip and cut in at the toe: ground 4 m from the line stands 0.96 m over the water at
  the lip and 1.85 m at the toe (falls of 1.5 m or more on slopes over 0.25, test medians, 10 falls).
- Flat water of 2 m or more within 12 m below the toe: about half of the falls under 3 m, a third of the higher ones.
- Slot gorges (both walls over 3 m high at 4 m from the line): 1 to 3% of the steep stations. One such wall: 17 to 24%,
  against 3% where the slope is under 0.15.

## Read
- DiBiase, Whipple, Lamb, Heimsath 2014 (GSA Bulletin, lamb.caltech.edu/documents/19645): the Chilao Creek knickzone,
  slope about 0.3, has 15 waterfalls with 45% of its 275 m. Same share as here. Falls set by joints have no plunge pool;
  where gravel passes, pools are deep.
- Groh and Scheingross 2021 (Geology 50, abstract, par.nsf.gov/biblio/10333755): 360 waterfalls, only above a slope of
  0.03, height over spacing grows with slope: falls form by themselves, as cyclic steps, not only at hard beds.
- Scheingross and Lamb 2016 (JGR, doi 10.1002/2015JF003620): falls 1 to 120 m high have pools 0.5 to 40 m in radius;
  0 to 5 m deep, most filled or partly filled with sediment. Lower Switzer Falls: 5 m high, radius 4.4 m.
- Rothman, Scheingross, McCoy (EGU25-16311): falls steepen and narrow a channel up to 100 m away. Not modelled.

## Generator
Every 16 steps of the river product (about 40 m) hold three falls. A stick broken at two random places gives their
heights, the sum is exact, so the line meets the product's again at the end of the group. Between falls the water keeps
the rest of the line's own height: it cannot rise. Share of the height: 0.38 x smooth(0.17, 0.36, slope of the group). On
gentler creeks the falls get fewer, not lower (the parts of the stick are raised to a power). form-creeks then shapes bed
and banks around the new line, with a bed slope of 0.12 for its small steps: beyond 0.15 its own steps would grow with
the slope and give 5.9 and 9.8 falls per 96 m where the lidar has 2 and 4.

The caller passes, beside form-creeks' `Channel`, the line in `Groups`: height lost and length of the group before, here
and after, and the height lost since the start of this one. `falls_picture.py` (`groups`) computes them in five lines.

Estimates: pool radius 0.5 h^0.9 (a line through the two ends of the field range, half of the one measured pair),
depth at most half the radius, every second pool filled; walls follow the line for 8 m; sill 1 m wider on each side.

## Against the test squares (margins set before the first run)
41 numbers, 35 inside. Misses: at slope 0.26 the octave of 16 to 32 m 0.265 (0.270 to 0.400) and the upper quartile of the
drops 0.298 (0.300 to 0.460); at slope 0.38 three octaves 0.114, 0.194, 0.321 (0.120 to 0.130, 0.200 to 0.230, 0.260 to 0.310);
0.85 falls per 96 m at slope 0.17 (at most 0.5), all of them small steps of form-creeks. Only 11 test windows are this
steep, so their quartiles are weak evidence. They were looked at after each change of the method (about eight times); the
constants were fitted on the fit squares only.

## On the real creeks outside the lidar
50 chains of the river product, sampled every 0.25 m, trough 4 m deep (ran on pod 4). The product gives one slope per reach
while its line has flat segments (grade over slope 0 to 2.8 there), so with the product's own `slope` the water of form-creeks
alone rises at 17% of the steep places, up to 9 cm per 0.25 m. With the line smoothed along the chain (Gaussian, 8 m), `slope`
the grade of that line and `cyc` summed without jumps, over 29 km steeper than 0.17: form-creeks alone 0.02%, with falls
nowhere (0 of 116,701 places).

## Not in a height page
Potholes and the vertical or overhanging part of a lip: pages have 1.1 m cells. They need rock blocks (cliffs, boulders).
Falls in dry gullies are not made: only the river product gives a line.

## Tried
- form-creeks alone on slopes over 0.2: too many small falls, evener between them in the lidar. Reverted to a cap.
- Heights that shrink with the share: right count at 0.28 only with falls of 1.2 m (lidar 1.9 m). Replaced by uneven parts.
- A share that fades where the coarse trough is shallow: water could rise. Replaced by a line that never leaves the ground.
- Walls that follow the line to the valley side: straight spokes in the hillshade. Now 8 m.
- One constant instead of a wider sill: 0.5, 1.2, 1.8 m at 2, 3, 4 m from the line at the lip, lidar 0.24, 0.48, 0.86.
- Fall heights from the slope at the asking place: one fall had several heights where the slope turns fast, water rose by up
  to 13 cm per 0.25 m on real creeks. Replaced by one height per group, taken from the line (`Groups`).
