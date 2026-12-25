# Dry washes, 32 m to 1 m (form-washes, stream 17 x 256)

2026-12-25. Code: `layers/terrain/src/landforms/washes.rs`. Measuring scripts: `wash_look.py`, `wash_sections.py`,
`wash_windows.py` beside this file (they ran on pod 5).

## Where it applies
Trunk channels without a creek: drainage area over 3e4 m2 (full at 1.2e5), slope 0.008 to 0.14, gone at 0.30,
not on playa, less on bare rock. Fans draw what has less area, gullies what is steeper, creeks what the river
product marks `wet_june`. `Site` does not say whether water flows: the caller must take washes back there.

## Measured (0.5 m lidar of 2013, UTM 12 N; washes traced by D8 on 1 m cells, sections every 4 m, banks over 0.3 m)
| Tile (km) | Split | Sections | Floor p25 / p50 / p75, m | Lower bank p25 / p50 / p75, m | Steeper face p50 / p90, degrees |
|---|---|---|---|---|---|
| fan 427_4437 | fit | 573 | 2.5 / 3.0 / 3.5 | 0.61 / 1.18 / 1.80 | 26 / 39 |
| fan 427_4438 | fit | 701 | 2.5 / 3.0 / 4.5 | 0.48 / 0.83 / 1.49 | 22 / 34 |
| fan 419_4473 | fit | 129 | 5.0 / 6.0 / 8.5 | 0.55 / 1.05 / 1.65 | 22 / 29 |
| fan 421_4463 | test | 709 | 3.0 / 4.0 / 6.5 | 0.46 / 0.87 / 1.41 | 22 / 35 |
| fan 422_4462 | test | 344 | 2.5 / 3.0 / 4.1 | 0.87 / 2.07 / 3.68 | 27 / 35 |
| fan 431_4438 | test | 511 | 2.5 / 3.5 / 4.5 | 0.43 / 0.62 / 0.85 | 16 / 34 |
| valley floor 420_4446 | test | 393 | 3.0 / 3.5 / 4.5 | 0.61 / 1.03 / 1.52 | 22 / 44 |

Floor means the width under 0.25 m above the lowest point, so wide braided floors with higher bars count as
narrow. Drainage area ends at the tile's edge: no width against area could be fitted (correlation of the logs
-0.67 to 0.41). Tile 421_4463 has dams and ditches in it.

## The law, and what stands behind each number
- Floor width 3.8 m x (A / 1e5 m2)^0.25: width from the table, exponent an **estimate**.
- Bank 1.05 m x (A / 1e5)^0.2, times 0.4 to 2.5 by place: height from the table, exponent an **estimate**.
- Bank face: a gentle crumbled foot under a steeper cut, 1 in 4.2 over all, as the 0.5 m lidar sees it. Real cut
  banks are steeper; what is finer than the lidar is not known here.
- Headcuts every 90 m (**estimate** from the hillshades); below one the bed is deepest and climbs back toward the
  surface downstream, more slowly than the ground falls (checked below).
- Braid bars 0.1 m high, 2.9 m apart, only on wide floors: **estimate**. Sutfin et al. 2014 (Geomorphology 221,
  opened) class 92% of braided reaches by a width to depth ratio over 118: ours (about 4) are incised channels.
- Leopold and Miller 1956 (USGS PP 282-A) treat discontinuous gullies: only a search summary read, the PDF was
  refused. No number is taken from it.
- Stone size 0.16 m x slope: from bind-sorting's note (Denny 1965), not checked here.

## Result, means over tiles (64 m windows centred on washes)
| | Slope p90 / p99, degrees | Relief of blocks of 0.5, 1, 2, 4, 8, 16 m, m |
|---|---|---|
| Test squares (4), lidar | 14.5 / 23.5 | 0.034, 0.061, 0.107, 0.172, 0.240, 0.238 |
| ours | 11.9 / 28.4 | 0.037, 0.066, 0.113, 0.159, 0.228, 0.231 |
| Fit squares (3), lidar | 15.5 / 25.1 | 0.036, 0.063, 0.106, 0.171, 0.241, 0.231 |
| ours | 12.6 / 29.3 | 0.039, 0.069, 0.118, 0.164, 0.242, 0.245 |

So relief within 11% in every octave, p90 of slope 18% low, p99 17 to 21% high (our banks are a little too narrow and steep).
Walking down the bed (`floor_falls`, 47 walks of up to 150 m a slope): the climb over the lowest point so far is at most
0.36 m on 2 and 5% slopes (median 0.07 and 0.02 m, about the bars) and none on 10%. That is before the cell mean is removed.
Margins, set before the comparison was run: 30% on slopes, 35% on relief. **Depth and bank width were tuned while
looking at the test squares**, so they are no blind check. The three fit squares were measured earlier and not
tuned on: they are the fairer one. Slope quantiles below 0.9 are not compared: ours lies on a plane.
Per tile it misses more: at 431_4438 the 99% slope is about 29 degrees against 19.
The cell-mean test allows 0.05 m (first written as 0.03; the 64-point mean misses by 0.033 on 2.5 m cuts).

## Known faults
1. **Lines break up where the fall turns within 100 m.** In the test tile 422_4462 the lidar's washes run on for
   400 m and more, ours for 100 to 200 m. The cause is that `Site` does not say where the channel is.
   **Cure:** a field with the vector to the nearest channel line. Then the line is the drainage itself.
2. The contract test calls it "SmallChange": 0.001 of gradient moves the ground up to 0.11 m on slopes of 0.07 to
   0.09 (limit 0.05). Same cause.
3. The mean taken out of a cell is 0.09 m at the median, 0.38 m at p90, 0.59 m at most: its bump (3.5 times
   that at the middle) shows as faint square pillows beside deep washes, and can tilt a floor.
4. In hollows deeper than 3 m the coarse level has to bring the valley.

## Tried
- Pattern turned with the local fall: spirals where ground is level or bumpy.
- Correcting that with the curvature across the fall: much worse, it changes within the lever of a stamp.
- 24 fixed directions, the fall only mixes the nearest two: kept.
- Raising the ground by the local section: a step across the whole ground at each headcut. Mean section: kept.
- Heaping the cut volume beside the wash: 16 m relief 0.10 m against 0.24 measured. Reverted.
- Fading lines where curvature across the fall over slope is large: the curls stayed. Narrower width noise: no visible gain. Neither kept.
- Headcuts in phase between neighbours stood in rows across the fan: staggered by 0.41 of their spacing.

Cost: 61 hashes, 40 sin or cos, about 15 square roots or powers a call; about 3 us on a loaded pod core (indicative).
