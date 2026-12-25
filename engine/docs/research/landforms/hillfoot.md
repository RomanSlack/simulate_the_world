# The foot of slopes: no generator needed

2026-12-25, form-hillfoot. **Result: the coarse height level leaves no crease at the foot of slopes. It is too
soft there, not too sharp.** A colluvial wedge on top would push the ground further from the lidar, so
`landforms/hillfoot.rs` was not written.

## The question

The brief supposed that coarse data turns the concave join between a slope and a floor into a crease. If so,
the lidar's join is longer, and its bend gentler, than the coarse surface at the same place.

## How it was measured (all of this was run)

`layers/terrain/tools/hillfoot_join.py`, 1 m lidar, three 10 km tiles (x43y450 and x44y450 of 2020, x43y451 of 2023).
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

1187 feet, 401 of them in test squares; the three tiles agree (L19 bend 0.60 to 0.62 of the lidar's). Medians; "foot too high" is how far the coarse surface lies above the
lidar at the foot, against the ground 48 m to both sides (mean and standard error).

| | Join W, m | Bend over 10 m, deg | Bend against lidar | Sharper than lidar | Foot too high, m |
|---|---|---|---|---|---|
| Test, all 401: lidar | 44 | 16.2 | | | |
| L19 | 48 | 9.4 | 0.63 | 8% | 0.42 +- 0.04 |
| L18 | 56 | 6.2 | 0.40 | 8% | 1.90 +- 0.14 |
| GLO | 52 | 6.5 | 0.41 | 11% | 4.03 +- 0.33 |
| Test, smooth joins (lidar W of 40 m or more), 221: lidar | 76 | 12.2 | | | |
| L19 | 76 | 7.0 | 0.61 | 5% | 0.18 +- 0.05 |
| L18 | 80 | 4.9 | 0.40 | 7% | 0.70 +- 0.12 |
| GLO | 68 | 5.6 | 0.45 | 13% | 1.75 +- 0.25 |

- On smooth joins, the case the brief asked about, under 0.5% of L19 feet have a join shorter than half the lidar's.
- 33% of all feet (393 of 1187) really are sharp (W under 20 m). There the coarse level is furthest off: too
  high by 0.87 m on L19, 3.9 m on L18, 7.9 m in GLO-30.
- The hillshade says the same: the lidar has crisp feet, every coarse version a soft shadow.

**Why:** a block mean averages curvature and cannot raise it, and at a concave foot it lies above the ground by
about b^2/24 times the curvature (derived). Catmull-Rom has a continuous slope, so it draws no crease between cells.

## What is not settled

- GLO-30 on smooth joins has 24% of its fitted W under half the lidar's. Its bends stay gentler (0.48), so I read
  this as noise in the fit, not creases. On the 33 cleanest joins 30% bend more sharply than the lidar, with a
  median ratio of 0.66: a few real false bends from GLO-30's own noise are likely.
- GLO-30 is a surface model with trees, so part of its height error at the foot is canopy. Not separated.
- The lidar's bend includes its fine roughness; the fitted W does not, and it agrees.
- Mountains and their front. Lake benches and the valley floor were not looked at separately.

## What would help instead

The opposite of a wedge: lower the foot. Measure whether subtracting b^2/24 times the coarse curvature brings
L19 closer to the held-out lidar. That is a correction of the page interpolation for every place, not a
landform, and most of the L18 error is gone wherever L19 exists. Not tried.

## Tried

- 2026-12-25: crease in the coarse level at slope feet: not there, bend 0.63 (L19), 0.40 (L18), 0.41 (GLO-30) of the lidar's. Stopped.
