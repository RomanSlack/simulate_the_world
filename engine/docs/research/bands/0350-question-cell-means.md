# Question for ADR 0350: which means are the data?

2026-12-25, lane band-30-10. **For the first lead and the owner to decide. Nothing is changed.** The condition today: the mean of every
30 m cell (level 18, about 33 m) is the data, so landforms may not change it. All numbers ran tonight:
`layers/terrain/tools/band_mean.py`, 0.5 m lidar (UGRC 2013) against the v4 pages. They are medians of windows.

## (a) Mean per level-18 cell or per level-17 cell?

**Level 18 is not what the five forms miss.** Test: take the real relief of lidar test tiles (34 windows of 448 m), keep its waves under 64 m, take the
cell means out as form-sum does (the smooth spline surface with the same means), and see what is left.

| Share of the power left, waves of | 8 to 16 m | 16 to 32 m | 32 to 64 m |
|---|---|---|---|
| Level 18, smooth surface (form-sum) | 1.00 | **1.00** | **.77** (steep .76, fan .83) |
| Level 18, bump inside each cell (`site.rs` `zero_mean`) | 1.02 | 1.30, false waves | .75 |
| Level 17, smooth surface | 1.00 | 1.00 | 1.00 |
| Level 17, bump | 1.00 | 1.00 | 1.02 |

The forms' miss is in "16 m blocks against 32 m blocks" (flatirons calls it 32 m, scree 16 m: same measure). Those blocks see waves of
about 32 to 64 m, not 16 to 32. What perfect relief would score there, with each lane's own way of treating the lidar:

| Form | Scores | Perfect relief would score | Who causes the miss |
|---|---|---|---|
| taluscones | .50 | .87 (steep tiles, bump) | generator |
| fans | .68 | .89 (fan tiles, bump) | generator, about two thirds of it |
| slabs | .31 | .87 (steep, bump) | generator |
| flatirons | .60 | .89 (steep, spline) | generator |
| scree | .60 | **.66** (steep, bump, straight lines between the means) | mostly the yardstick and the bump, not the generator |

- With level 17 perfect relief scores .88 on steep tiles in place of .89. **It gains nothing in this number.**
- The lanes tested with the bump. It adds 30% false power at 16 to 32 m and draws the dots 32 m apart that made scree, flatirons and taluscones
  hold their broad waves back (their "Tried" lists). form-sum's spline has no such dots. Try broad waves again with the spline first.
- Limits: the tiles are steep ground in general, not each lane's own places. "Perfect" has no waves over 64 m.

**Recommendation: keep level 18.** GLO-30's level-18 means do carry something that level 17 lacks: with the slope of the parent cell taken out they follow the
lidar's with a correlation of .88 on steep ground and .97 on foothills, at .83 of its size. The 32 to 64 m waves the radar lacks belong to
band-100-30's fill, which works before the forms.

## How good are the means that are held?

GLO-30 pages against the lidar mean of the same cells, 75 windows outside the lidar pages, window median removed, m:

| | Steep (29 windows, 35 degrees) | Foothill (9) | Fan (21) | Valley (16) |
|---|---|---|---|---|
| Error of a level-18 mean, RMS | **3.0** | 1.1 | .30 | .11 |
| 90% lie within | 4.6 | 1.8 | .41 | .18 |
| after the best sideways shift | 2.6 | 1.0 | .27 | .11 |
| Error of a level-17 mean, RMS | 2.5 | .86 | .19 | .07 |
| Error in the most hollow tenth / the most crested tenth | +2.2 / -2.5 | +1.9 / -.5 | +.3 / -.2 | 0 / -.1 |
| What keeping level-18 means takes from real relief under 64 m, RMS (test tiles) | .63 | .38 | .13 | .05 |

- So on steep ground the exact mean protects a value that is wrong by 3 m, five times what the rule takes from the relief. The error is mostly longer
  than 64 m (2.5 of 3.0 m), so level 17 does not escape it either. Part may be trees, part a change of datum (not separated).
- band-100-30's numbers, checked: hollows too high and crests too low is confirmed, here larger because the ground is steeper. Its share of relief too:
  the radar keeps .32 of the lidar's RMS at 45 m and .60 at 64 m on fit tiles. The "68 m cell" is **not** confirmed: of the widths tried (30, 45, 60, 75 m)
  a 45 m blur fits the bends of the surface best. 68 m is what the hollows alone ask for.

## (b) May the coarse surface be corrected before the forms go on?

page - k x its Laplacian, the change limited. Windows over 13 degrees; the lidar's own most hollow and most crested tenths, m:

| k, m2; limit, m | Fit (29): RMS error, hollows, crests, bends | Test (9): the same |
|---|---|---|
| none | 2.38, +2.26, -2.50, .82 | 1.37, +1.68, -1.40, .86 |
| 56 (form-crests), none | 2.37, +1.68, -1.51, .91 | 1.21, +1.15, -.71, .93 |
| 56, 1 m | 2.37, +1.90, -1.62, .89 | 1.21, +1.15, -.71, .93 |
| **112, 2 m** | **2.31, +1.13, -.82, .96** | **1.17, +.57, -.15, 1.00** |
| 112, none | 2.31, +1.09, -.57, .98 | 1.19, +.50, +.07, 1.03 |
| 200, 2 m | 2.49, +.86, -.39, 1.03 | 1.23, -.09, +.12, 1.09 |
| 200 (band-100-30), none | 2.53, -.11, +.66, 1.11 | 1.35, -.43, +1.46, 1.15 |
| 300, none | 2.95, -1.49, +1.98, 1.26 | 2.08, -1.45, +3.05, 1.29 |

"Bends" is the RMS bend of the surface over the lidar's. No limit at 200 overshoots the crests here too.

**Recommendation: yes, once, k = 112 m2, at most 2 m, on level 18 outside the lidar only, before the fill and the
forms, and the corrected means are then the data that every form keeps.** It halves the bias at hollows and cuts it to a third or less at crests, and
brings the bends to .96 to 1.00 of real. It does not make the cells right: the RMS error falls only by 3% on fit and 15% on test windows.
The reason to do it is the systematic shape, not accuracy. Chosen on the fit windows (lowest error, with a limit as a guard).
Not on fans and floors: their error is a few decimetres and partly roofs and trees.

Open: band-100-30's cutting already lifts crests by 3 m, so the correction and the fill must be tested together, not added blindly.
Not tested: any picture, water that has to run downhill after the correction, land outside Utah.

## What to decide

1. Keep the mean per level-18 cell (recommended), or per level-17 cell?
2. May the level-18 surface outside the lidar be corrected first, by at most 2 m (recommended), or is the radar value untouchable?
