# Glacial cirques below 32 m

Lane `form-cirques`, 2026-12-25. Code: `layers/terrain/src/landforms/cirques.rs`, hash stream 7 x 256.
The bowl is in the survey. This adds plucked headwalls and scoured floors from 32 m down to about 1 m.

## Process

- **Floor.** Sliding ice grinds the up-ice side of a bump and pulls joint blocks off its down-ice side: roches
  moutonnees. [Jonkman 2019](https://www.su.se/download/18.11777a0b1993704a0587f48/1758033521637/Bachelor%20degree%20project%20in%20Geology%2015hp%20%7C%20Ben%20Jonkman2019_ben-jonkman_bsc-geology_15hp.pdf)
  (bachelor thesis, Drumnadrochit, Scotland; opened) measured a mean length of 10.5 m (2.4 to 45.1), length : width
  2.08, length : height 8.9, and all humps within 44 to 78 degrees of compass direction.
- **Headwall.** Frost breaks rock in and above the bergschrund and the ice carries it off:
  [Sanders et al. 2012](https://www.uspermafrost.org/201207_pma) (abstract read, not the paper).
- **Rest.** Rubble fills treads to its angle of rest.

## Measured (USGS 1 m lidar 2020, tiles x43y450 and x44y450)

32 m block means, interpolated, are taken off first, so relief does not include the tilt of the ground.
"Test" squares have (E km + N km) % 3 = 0.

| What | Number |
|---|---|
| Relief at 2, 4, 8, 16 m, scoured floors, 5 fit windows of 128 m | 0.24, 0.43, 0.69, 1.06 m |
| The same, walls, 4 fit windows | 0.36, 0.63, 1.03, 1.46 m |
| Relief in the 8 m octave at 11, 17, 24 degrees | 0.34, 0.51 to 0.67, 0.82 m |
| Gradient across the grain over along it, floors | 1.6 to 2.3 |
| Steep side against the 500 m fall, skew of the gradient, 1161 rough windows | -0.39 (median): it looks down-ice |
| Slope p10 on ground whose 32 m slope is over 34 degrees | 27 to 39, mostly 31 to 33 degrees |
| Share of closed hollows over 0.2 m deep, 8 floor windows | 0.0 % |

**Ice direction.** The grain is one direction per cirque: within 8 to 13 degrees of its mean in
most km squares of E 439 to 441, N 4493 to 4495. Median angle between grain and fall, by how far the surface is smoothed:

| Gaussian sigma, m | 60 | 200 | 400 | 600 | 800 | 1200 | 1600 |
|---|---|---|---|---|---|---|---|
| Fit squares, degrees | 32 | 28 | 24 | 25 | 24 | 25 | 31 |
| Test squares, degrees | 33 | 24 | 14 | 11 | 11 | 16 | 32 |

45 would be chance. So `Site` needs `ice`, the fall smoothed over 600 m. Caution: bedding strikes about the same
way in part of this area, and I did not separate the two.

**Foot of the wall.** Stacked over all fit feet, the lidar shows no fixed slope at which the bend sits. The notch in
`foot()` is therefore weak (0 to 0.5 m) and an **estimate**; the visible break comes from the wall's blocks ending.

## Generator

`raw_along(s, seed, ice, scoured)`; `raw(s, seed)` takes the local fall for the ice and `scoured(s, seed)`, a noise
of about 130 m patches, for bare or covered; `relief` takes the mean out; `weight`.

- Lattices are turned by Pythagorean triples in 32 bit integers, so no level follows the planet's grid.
- `humps`: cells stretched along the ice, each with its own height, rising down-ice, ending in a joint.
- `ribs`: rounded backs with sharp clefts along the ice.
- `blocks`: joint blocks at 32 to 1 m that lean back from the fall and drop to the next.
- Low ground is filled, half the relief is left at 11 degrees.
- Every size times `lacks(wave)` (band-30-10) with `HALF_WAVE` = 80 m until `Site` has the field.
- Cost: at most about 95 hashes and 25 square roots; 1.4 to 3.5 us per `raw` on one busy pod core.

## Against the lidar

**Random places, test squares** (`raw_along` with the measured ice and the default `scoured`): 7 floors and 7 walls of
128 m, drawn once by seed after all constants were fixed, weight over 0.5, no choice by eye, none within 200 m of
a window used before (except one wall that an earlier draw had shown).

| | Slope p10, p25, p50, p75, p90, p99, degrees | Relief at 2, 4, 8, 16 m, m | Made / lidar |
|---|---|---|---|
| Floor, lidar | 9.9 14.1 19.7 25.3 31.0 46.4 | 0.13 0.25 0.40 0.62 | |
| Floor, made | 8.5 13.1 18.5 24.4 31.1 50.2 | 0.15 0.24 0.35 0.45 | 1.12 0.98 0.87 0.73 |
| Wall, lidar | 32.4 36.4 41.7 49.7 59.5 72.8 | 0.38 0.68 1.10 1.51 | |
| Wall, made | 29.7 35.1 41.3 49.3 59.5 72.1 | 0.36 0.66 1.12 1.95 | 0.94 0.98 1.02 1.29 |

Those are means. One window can be 0.3 or 3 times as rough as the lidar there: the generator does not know which
floor is bare. The same draw in fit squares gave floors 1.33 to 0.90 and walls only 0.63 to 0.75.

**Scoured places chosen by eye** (`scoured` = 1; six windows in test squares, constants in the Rust test). Margins were
set before the first look: 6 degrees (9 at p99), relief 0.65 to 1.5 times.

| | Slope p10, p25, p50, p75, p90, p99, degrees | Relief made / lidar at 2, 4, 8, 16 m |
|---|---|---|
| Floor, lidar | 11.8 17.7 24.1 32.0 41.5 60.9 | |
| Floor, made | 11.3 17.6 25.5 33.9 42.4 61.2 | 1.13 1.03 0.91 0.77 |
| Wall, lidar | 31.3 34.6 39.2 53.5 65.7 77.0 | |
| Wall, made | 25.6 32.8 41.7 54.6 65.0 75.9 | 0.91 0.91 0.94 1.05 |

These six are not untouched: the wall failed at p10 (22 to 23 against 31), I then found the rest-angle rule in the fit
windows and added it, and later runs were looked at while tuning. The margins never moved.

## Misses

- Closed hollows at `scoured` = 1: lidar 0.0 %, made 0.0 to 3.1 % of the area, up to 2.4 m deep. The rock
  basins asked for exist in the survey as lakes, not at this scale. `bind-drainage` should fill or breach them.
- Walls have too much flat ground (p10 3 to 6 degrees low). Floors at 16 m have 0.75 of the relief.
- Humps are too even in size; the lidar has longer ribs and quiet patches. Grain 1.5 made, 1.5 to 2.3 lidar.
- `s.rock` is 0.00 to 0.02 on floors that are bare in the lidar, so `scoured` is a noise. A measured share
  of bare rock per 32 m cell would fix the single windows.
- `weight` limits (2400 to 2700 m, aspect, `cliff_above`) are estimates for 40.6 N. Elsewhere the height must
  follow the old snowline.

## Tried

1. Blocks and humps on the planet's lattice: slopes right, picture a tartan of grid lines. Dropped.
2. Humps as separate bumps (highest one wins): looked like shells, and 32 m domes from the mean. Dropped.
3. Blocks sized by the metric's altitude with a cut-off in metres: steps of 4.4 m on askew cells, found by
   bind-seams' contract run. Cut-off is now in cell units; the run passes.
4. Humps at 64 m: larger cell means, so more domes. Dropped.
5. Block levels up to 32 m on the floor: isotropic crags. Now only on the broken ends.
6. Every floor scoured: 1.7 to 2.4 times too rough on eight random floors. Hence `scoured`.
7. Ribs 6 to 13 m wide: combed look. Widened to 14 to 25 m with a finer set on top, and bent at the joints.
