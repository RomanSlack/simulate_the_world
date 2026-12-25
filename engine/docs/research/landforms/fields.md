# What a place knows: field values at known landforms

`layers/terrain/src/landforms/fields.rs` fills `Site` (ADR 0351, proposed). This is what it answers at 30
places in the 1 m lidar tiles whose landform was read off a hillshade (700 m window, point in the middle),
before the fields were looked at. Pages: terrain v4 level 19; geology rock v21q level 18. Ran on pod 5, 2026-12-25.

| place | E, N km (UTM 12) | elev m | slope | curv along 1/m | curv across 1/m | area m2 | above channel m | cliff above m | ground | rock |
|---|---|---|---|---|---|---|---|---|---|---|
| debris-flow cone, middle, channels beside it | 440.53, 4491.52 | 2203.8 | 0.224 | 0.00048 | 0.00102 | 136524 | 1.4 | 190.6 | Colluvium | 0.000 |
| talus cone below a chute | 442.52, 4492.30 | 2450.8 | 0.411 | 0.00193 | -0.00089 | 75749 | 15.6 | 293.6 | Colluvium | 0.001 |
| cone, right flank | 443.20, 4492.28 | 2433.1 | 0.222 | 0.00015 | -0.00149 | 50293 | 22.1 | 239.3 | Colluvium | 0.000 |
| talus apron below a rock wall | 438.20, 4491.71 | 2033.4 | 0.736 | 0.00114 | 0.00134 | 4768 | 85.2 | 282.7 | Colluvium | 0.001 |
| scoured cirque floor beside a lake | 440.93, 4494.82 | 2674.8 | 0.082 | 0.00329 | 0.00073 | 27879 | 1.0 | 164.2 | Colluvium | 0.000 |
| cirque floor, hummocky debris | 442.13, 4495.01 | 2846.4 | 0.286 | 0.00540 | 0.00631 | 8042 | 33.2 | 192.9 | Colluvium | 0.000 |
| talus sheet at the foot of pinnacles, cirque | 438.30, 4494.10 | 2971.7 | 0.677 | 0.00589 | -0.00252 | 8989 | 89.9 | 380.1 | Colluvium | 0.085 |
| ridge wall above a cirque | 442.50, 4495.14 | 3004.6 | 0.984 | 0.00024 | 0.00527 | 978 | 302.7 | 74.5 | Quartzite | 0.757 |
| floor of a glacial trough, small creek | 441.45, 4497.55 | 2292.8 | 0.098 | 0.00082 | 0.00255 | 184312 | 0.2 | 291.7 | Colluvium | 0.000 |
| toe of a slope at the floor of Little Cottonwood | 441.41, 4491.72 | 2269.9 | 0.207 | 0.00109 | 0.00012 | 31274 | 16.7 | 205.4 | Colluvium | 0.000 |
| broken quartzite face | 436.35, 4497.90 | 2098.9 | 0.908 | -0.00510 | 0.01651 | 3003 | 89.3 | 275.3 | Quartzite | 0.300 |
| chute between ribs, granite and quartzite wall | 438.92, 4493.45 | 3051.4 | 1.095 | -0.00712 | 0.00492 | 5944 | 116.2 | 357.7 | Quartzite | 0.773 |
| bedded ledges | 434.35, 4501.10 | 2511.6 | 1.046 | 0.00264 | -0.00008 | 1717 | 157.5 | 180.4 | Quartzite | 0.622 |
| bedded ledges | 435.56, 4500.66 | 2548.2 | 0.686 | 0.00036 | 0.01418 | 4295 | 205.1 | 209.2 | Quartzite | 0.550 |
| flank between gullies | 435.55, 4504.25 | 1928.2 | 0.822 | -0.00010 | 0.01518 | 2590 | 189.6 | 242.7 | Colluvium | 0.081 |
| gully line, soil and rock | 436.13, 4496.80 | 1773.0 | 0.389 | 0.00426 | 0.01791 | 193499 | 0.8 | 315.5 | Colluvium | 0.013 |
| small gully in a side valley | 437.44, 4490.50 | 2383.9 | 0.463 | 0.00045 | 0.01015 | 91558 | 7.7 | 293.6 | Colluvium | 0.020 |
| smooth soil slope | 433.40, 4506.69 | 1690.8 | 0.551 | -0.00073 | -0.00096 | 1055 | 74.4 | 0.6 | Colluvium | 0.000 |
| soil slope, faint swales | 434.60, 4506.90 | 1960.6 | 0.572 | -0.00119 | 0.00270 | 4827 | 136.6 | 205.8 | Colluvium | 0.000 |
| smooth soil slope, high | 448.50, 4499.45 | 2665.2 | 0.546 | -0.00067 | 0.00144 | 5709 | 151.5 | 8.4 | Colluvium | 0.000 |
| terrace tread, Lake Bonneville (built over) | 432.65, 4495.60 | 1545.0 | 0.054 | -0.00106 | 0.00014 | 3340 | 20.4 | 0.0 | Alluvium | 0.000 |
| foot of the riser above it | 433.07, 4495.69 | 1556.3 | 0.315 | 0.00923 | -0.00066 | 42403 | 6.3 | 1.1 | Colluvium | 0.000 |
| floodplain inside a bend of the Jordan | 421.95, 4505.60 | 1291.0 | 0.002 | -0.00018 | -0.00017 | 341 | 0.5 | 0.0 | LakeBeds | 0.000 |
| bank of the Jordan | 423.18, 4502.70 | 1297.2 | 0.017 | -0.00085 | -0.00034 | 471 | 4.2 | 0.0 | LakeBeds | 0.000 |
| plain of the old lake bed | 425.40, 4505.85 | 1298.3 | 0.008 | 0.00025 | 0.00023 | 2070 | 0.8 | 0.0 | LakeBeds | 0.000 |
| behind an end moraine | 433.19, 4490.76 | 1751.8 | 0.244 | 0.00238 | 0.00253 | 8059 | 13.3 | 114.9 | Colluvium | 0.000 |
| outer side of a moraine | 432.55, 4491.10 | 1640.0 | 0.396 | 0.00486 | 0.00235 | 2965 | 39.8 | 0.5 | Colluvium | 0.000 |
| creek in a gorge, road beside it | 436.534, 4497.045 | 1706.9 | 0.366 | 0.00699 | 0.00284 | 4076 | 12.2 | 300.8 | Colluvium | 0.008 |
| ridge crest | 435.65, 4494.73 | 2610.2 | 0.704 | -0.00290 | -0.00673 | 668 | 399.0 | 111.0 | Quartzite | 0.222 |
| foot of a debris cone | 440.45, 4491.40 | 2175.1 | 0.167 | 0.00077 | 0.00244 | 164906 | 0.9 | 130.6 | Colluvium | 0.000 |

Slope is rise over run at about level-18 support (35 m). It agrees with a plane fitted to the lidar in 34 m windows
to 0.03 at the median of these places, and elevation to 0.7 m.

## What this says about thresholds
- `rock` is 0.00 to 0.02 on every soil, talus, cone and fan place, 0.22 to 0.77 on faces, ledges and crests, 0.08 on broken flanks. A step between 0.05 and 0.2 divides them.
- `area` counts one cell's own water: 300 to 1,000 m2 on crests, plains and smooth slopes, 1e3 to 9e3 on open slopes, 5e4 to 2e5 in gullies and on cones below a chute. It is a line one to three 17 m cells wide: 10 m beside a creek it is small again (creek: 4e3). Test `area` for a channel, `above_channel` for being near one.
- `above_channel`: channels begin between 3e4 and 3e5 m2. Under 2 m in the channel, 10 to 30 m at a slope's toe or on a cone, 75 to 400 m on slopes and crests.
- `cliff_above` is not a yes or no: 130 to 360 m in every steep canyon, also at gullies and ledges themselves. Combine it with slope and rock (talus: over 100 m, rock under 0.1, slope 0.35 to 0.8). It is 0 to 8 m on the soil slopes away from cliffs, and 206 m on one that has cliffs above.
- Curvature: open slopes are within 0.003 of zero, gully lines have 0.010 to 0.018 across the fall, crests -0.007 across. The mean over 35 m hides anything narrower.
- `ground` says what lies at the surface: the mapped rock only where a tenth of the cell or more is bare. Talus, soil and gully floors on quartzite answer Colluvium, not Quartzite.

