# Soil-mantled slopes: relief from 32 m to 0.5 m

2026-12-25, lane form-creep. Code: `layers/terrain/src/landforms/creep.rs`. Measuring scripts beside this file.

## Process and law
Roots, burrows, shrub mounds and hooves roughen the ground, creep smooths it. Expected roughness variance is
C x making rate / K (K = topographic diffusivity): [Doane et al. 2024](https://par.nsf.gov/servlets/purl/10598057),
AGU Advances, eq. 1, read. Neither the rate nor K is measured here, so the strengths are fitted to lidar and
the law only gives the form. Terracette spacing of 0.8 to 2.1 m comes from a search summary of "Terracettes: Animal,
Vegetable, or Mineral?", not from the paper itself.

## Measured (ran)
x43y450, soil cells of 32 m (median slope at 4 m under 45 degrees at its steepest and at most 12 over the cell's), 2 km tiles
in a chequerboard: 4327 cells. The 32 m block means, Catmull-Rom between them, are subtracted from the 2013 and 2023
surveys alike. The mean product of both keeps the ground and drops noise they do not share.
"Plane-free" = a block mean minus the mean of its four neighbours. Octave relief of the residual still contains
the tilt of the 16 to 32 m forms: from 1 to 4 m it nearly doubles per octave, as a plain tilt would.

| Plane-free relief, RMS cm, blocks of | 1 m | 2 m | 4 m | 8 m |
|---|---|---|---|---|
| 25 to 30 degrees, fit squares | 1.6 | 4.5 | 10.4 | 23.4 |
| 25 to 30 degrees, held-out squares | 1.6 | 4.6 | 11.1 | 25.3 |
| Noise in one survey | 2.6 | 3.7 | 3.7 | 3.1 |

- **At 1 m the noise is larger than the ground.** One survey copied as terrain is about 1.9 times too rough there.
- Relief hardly depends on slope from 10 to 34 degrees, is half to 0.8 of that under 6, and 1.3 to 1.5 times it at 36 to 40.
- Aspect: north-facing 8% (mean) to 20% (median) rougher than the rest. Weak.
- All sizes are rough or quiet together: correlation of log relief 0.7 to 0.9 between neighbouring octaves.
- Slope variance across over down the fall: 1.8 to 2.1 at 25 to 35 degrees.
- The 0.5 m tiles show 2.0 to 2.9 cm at 0.5 m in one survey: the size of the noise, so relief there is an estimate (0.4 to 0.6 cm).

## Generator
Stamps in 3 x 3 cells: swales of level 18 and 19, pit and mound of level 20 and 21, lumps of level 22, terracettes
(25 to 40 degrees, soil grounds, patches). Slips with a scar belong to form-landslides. The strength of terracettes is an estimate.
Per raw() call: 54 feature hashes and 8 for patches. The mean of a cell needs 64 raw calls: take it once per cell.

## Tried
1. Broad swales of 45 m wave: matched the 16 m octave, drew 32 m pillows (the zero-mean bump). Hillshade showed it. Dropped.
2. Swales alone: matched every plane-free band within 11%, looked like scratches down the fall. Pits and lumps now carry the fine bands.
3. Narrow young pits: read as small craters. Widened.
4. Patches of 0.4 log strength: 99% slope 2.3 degrees too steep, against 4.9 in try 1. Lowered to 0.3.
5. Swales within 50 degrees of the fall: across over down 2.4 at 27.5 degrees. Within 70: 1.45, and the 8 m plane-free band fell to 0.86.
   Kept 60, a longer wave (38 m) and less spread between stamps: fewer scratches in the hillshade.

## Result (ran, version with 60 degrees)
Made over measured, held-out squares. Margin 20%, set before the first run.

| Slope | 1 m | 2 m | 4 m | 8 m, plane-free | octave 8 m | octave 16 m | across over down |
|---|---|---|---|---|---|---|---|
| 4.5 | 1.02 | .85 | .87 | .92 | .84 | .60 | 1.03 |
| 27.5 | 1.07 | .89 | .87 | .84 | .65 | .38 | 1.70 |
| 36 | 1.11 | .93 | 1.04 | 1.10 | .84 | .48 | 1.71 |

- Slope quantiles, six windows, made minus lidar: +.34 +.45 +.09 +.07 +.41, and p99 +2.19 degrees (margin 1.5, missed).
  These windows were looked at while tuning: not blind.
- Blind, by form-creep-b2, on the first version (58729dfd0) and ten windows drawn by seed: relief 0.67 of the lidar at 1 to 4 m and
  0.31 at 16 m; mean log error .659 against .318 for `creep_b2.rs`. The present version has not been judged there.
- The present file fails `known_misses` (octaves at 8 and 16 m) on purpose; it is ignored by default.
- Next: fit strength to the drawn windows' spread (rough places are missing), on fit squares only, then judge on new windows.
