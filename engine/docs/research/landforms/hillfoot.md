# The foot of slopes: no generator needed

2026-12-25, form-hillfoot. **Result: the coarse height level leaves no crease at the foot of slopes. It is too
soft there, not too sharp.** A colluvial wedge on top would push the ground further from the lidar, so
`landforms/hillfoot.rs` was not written.

## The question

The brief supposed that coarse data turns the concave join between a slope and a floor into a crease. If so,
the lidar's join is longer, and its bend gentler, than the coarse surface at the same place.

## How it was measured (all of this was run)

`layers/terrain/tools/hillfoot_join.py`, 1 m lidar, two 10 km tiles of the Wasatch (x43y450, x44y450, 2020).
A foot is a place with over 20 degrees above it and under 10 below it (20 to 80 m away on each side), on a
straight contour. Curvature plays no part in the choice. At each foot a 20 m wide, 180 m long profile is fitted
with two straight slopes joined by a parabola of length W (W = 0 is a crease). The second number is the sharpest
easing of the slope over 10 m. The same positions are read from three coarse surfaces:

- **L19, L18:** 18 m and 36 m block means of the lidar with Catmull-Rom between them, as the engine draws pages.
- **GLO:** the real Copernicus GLO-30, sampled and interpolated as `build_pages.py` and `height.rs` do. This is
  what lies outside the lidar, where the landform relief will act.

Ideal feet of known W went through the same path first: a crease (W 0) reads 0 on the 1 m surface and 24 m
on L19, 44 m on L18; joins of 60 m or more read within 12 m of the truth on all three.

## Numbers

787 feet, 282 of them in test squares. Medians; "foot too high" is how far the coarse surface lies above the
lidar at the foot, against the ground 48 m to both sides (mean and standard error).

| | Join W, m | Bend over 10 m, deg | Bend against lidar | Sharper than lidar | Foot too high, m |
|---|---|---|---|---|---|
| Test, all 282: lidar | 48 | 14.3 | | | |
| L19 | 54 | 7.9 | 0.63 | 6% | 0.40 +- 0.05 |
| L18 | 64 | 5.6 | 0.40 | 8% | 1.74 +- 0.17 |
| GLO | 52 | 6.5 | 0.44 | 14% | 3.74 +- 0.41 |
| Test, smooth joins (lidar W of 40 m or more), 169: lidar | 76 | 10.7 | | | |
| L19 | 76 | 6.7 | 0.61 | 3% | 0.16 +- 0.04 |
| L18 | 88 | 4.6 | 0.40 | 6% | 0.68 +- 0.11 |
| GLO | 64 | 5.6 | 0.49 | 17% | 1.52 +- 0.26 |

- On smooth joins, the case the brief asked about, no L19 foot has a join shorter than half the lidar's.
- 28% of all feet (224 of 787) really are sharp (W under 20 m). There the coarse level is furthest off: too
  high by 0.92 m on L19, 4.0 m on L18, 8.3 m in GLO-30.
- The hillshade says the same: the lidar has crisp feet, every coarse version a soft shadow.

**Why:** a block mean averages curvature and cannot raise it, and at a concave foot it lies above the ground by
about b^2/24 times the curvature (derived). Catmull-Rom has a continuous slope, so it draws no crease between cells.

## What is not settled

- GLO-30 on smooth joins has 27% of its fitted W under half the lidar's. Its bends stay gentler (0.49), so I read
  this as noise in the fit, not creases. On the 28 cleanest joins 36% bend more sharply than the lidar, with a
  median ratio of 0.71: a few real false bends from GLO-30's own noise are likely.
- GLO-30 is a surface model with trees, so part of its height error at the foot is canopy. Not separated.
- The lidar's bend includes its fine roughness; the fitted W does not, and it agrees.
- Mountain tiles only. Valley and lake benches are not in these numbers.

## What would help instead

The opposite of a wedge: lower the foot. Measure whether subtracting b^2/24 times the coarse curvature brings
L19 closer to the held-out lidar. That is a correction of the page interpolation for every place, not a
landform, and most of the L18 error is gone wherever L19 exists. Not tried.

## Tried

- 2026-12-25: crease in the coarse level at slope feet: not there, bend 0.63 (L19), 0.40 (L18), 0.44 (GLO-30) of the lidar's. Stopped.
