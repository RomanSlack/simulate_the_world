# Soil slopes as one noise steered by the fall (form-creep-b2, stream 43)

Rival of `creep.md`, which adds up single forms (swales, pits, lumps, terracettes, slumps).

## Law, measured
Ground that the 2013 and 2023 surveys share in 32 m cells of x43y450 (`creep_measure.py` of form-creep), 3,565 fit
cells with slopes of 3 to 40 degrees. Least squares on the logarithm of the RMS relief per octave of block means:

| | 1 m | 2 m | 4 m | 8 m | 16 m |
|---|---|---|---|---|---|
| straight slope of tangent 0.5, cm | 5.3 | 9.8 | 16.6 | 25.6 | 36.0 |
| facing north, log | .07 | .07 | .09 | .09 | .10 |
| curvature across, per 0.01/m, log | .16 | .18 | .18 | .15 | .07 |
| amount of curvature along, per 0.01/m, log | .40 | .44 | .51 | .63 | .81 |
| spread left between cells, log | .43 | .45 | .48 | .54 | .70 |

- Slope hardly matters above 5 degrees (power 0.18 to 0.31).
- **Roughness is patchy, and in all octaves at once:** what is left over correlates 0.83 to 0.98 between the
  octaves up to 8 m, and 0.54 at 32 m, 0.27 at 64 m, 0.09 at 128 m distance.
- Slope variance across the fall is about twice that down it (15 degrees and steeper), equal at 10.

## Generator, `creep_b2.rs`
Gradient noise on levels 18 to 22 (32 to 2 m). The lattice gradients are stretched across the fall and shortened down it,
so the lattice never turns or tears. The two long octaves are the mean of two places up and down the fall. The
three long ones are partly folded (narrow hollows). One field of 64 m cells makes places rough or quiet in all
octaves. No single forms: no terracettes, no pit and mound, no slumps.
Cost of `raw`: 32 hashes (creep.rs: 71 by its own count), about 30 square roots and exponentials (counted by eye).

## Judge
`tools/creep_compare.py` with `creep_compare.rs` runs both files on the same windows, takes the same smooth surface
(32 m block means, Catmull-Rom) from lidar and generator, and uses only what both surveys share.
Needs `creep_measure.py` (form-creep) and `landform_stats.py` beside it.

## Result (ran 01:09, constants frozen before the first test run, creep.rs at 58729dfd0)
Mean |log ratio| of RMS relief to the lidar, octaves 1 to 16 m, and mean |difference| of slope quantiles at 2 m.
One noise seed. "Drawn": seeded draw from test squares, windows that overlap the six left out.

| 128 m windows | relief, steered | relief, creep.rs | slope, steered | slope, creep.rs | steered better (relief, slope) |
|---|---|---|---|---|---|
| the six of creep.rs (its author tuned while looking at them) | .372 | .363 | 0.96 | 0.66 | 4 and 2 of 6 |
| first two drawn | .484 | .600 | 1.33 | 1.21 | 1 and 1 of 2 |
| all ten drawn | .318 | .659 | 1.52 | 1.67 | 8 and 6 of 10 |

- Two windows decide nothing: one each. Ten are still few, and all lie in one 10 km tile.
- With 3 noise seeds the 16 m octave of creep.rs is .31 of the lidar on the 12 drawn windows, steered .74. At 1 to 4 m: .67 to .68 against .88 to .93.
- On the smoother six, steered is too rough: 1.5 to 1.7 times the lidar at 1 to 8 m (creep.rs .76 to 1.05).
- **Hillshade: creep.rs looks closer on smooth slopes.** Steered leaves separate rough, dark patches the lidar does not have.
  On the 256 m fit windows it was the other way round (older creep.rs, 5ccc3d9d8): steered had ribs, creep.rs worms.
- Part of the drawn windows' relief is gullies. If form-gullies adds those, the strength of steered counts them twice.
- `landform-contract`: PASS. Under the same load creep.rs took 2.3 to 4.4 times as long per call; the pod was too full for absolute times.

## Tried
- Six isotropic-lattice octaves, stretch 1.25 / 0.66, no fold: across over down 1.7 against 2.3 to 3.2 in the lidar, 16 m octave .59.
- Fold .5 to .7: narrow hollows, but too strong fine octaves and p99 slope 2.7 to 3.4 degrees too steep. Kept .35.
- Long octaves as the mean of two places along the fall: slope error 1.25 to 0.96 degrees on the fit windows. Kept.
- Lattice points past a face edge were not wrapped: steps up to 2.5 m there, found by landform-contract. Fixed.

## Not done
No tests inside `creep_b2.rs`. The fold, stretch and strengths were tuned by hand on 16 fit windows, not solved. Next: less spread between places
(`SPREAD`, bend term), then a fresh draw: the windows above are used up.
