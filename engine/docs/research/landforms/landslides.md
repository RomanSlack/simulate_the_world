# Landslides and slumps, 32 m to 2 m

Lane form-landslides, 2026-12-25. Code: `layers/terrain/src/landforms/landslides.rs`. Hash stream 12 x 256.
Each number is marked (M) measured here, (R) read in a source that was opened, (E) estimate.

## Where and how often
Source: Utah Geological Survey landslide compilation (25,589 polygons) and lidar inventory (2,381 polygons), served by
gis.utah.gov: `services1.arcgis.com/99lidPhWCzftIe9K/.../LandslideCompilationPolygons`, `LandslideInventoryPolygons`.
Described in UGS Map 246DM (https://ugspub.nr.utah.gov/publications/hazards_maps/m-246/m-246.pdf).

- (M) Sum of the compiled polygons: 4,762 square miles, 5.6% of Utah (overlaps not removed).
- (M) Area quantiles 10/25/50/75/90%: 4,000 / 13,600 / 61,400 / 217,000 / 671,000 m2.
- (M) Lidar inventory, length over width, median: debris slides 1.9, rotational slides 1.7, earth flows 2.5. Median length: 275, 805 and 951 m.
- (M) Named moving units in the compilation, most frequent first: Wasatch Formation, Chinle, Tropic Shale, Farmington Canyon Complex, Carmel, North Horn, Norwood Tuff. Most polygons name none. Claystone, shale and tuff lead; the metamorphic Farmington Canyon Complex is the exception.
- (M) Share of 32 m cells inside a mapped slide, four 1 m tiles (E 420 to 450, N 4490 to 4510 km, above 1,400 m, 160,000 cells):

| slope, degrees | 0-3 | 3-6 | 6-9 | 9-12 | 12-15 | 15-18 | 18-22 | 22-26 | 26-30 | 30-35 | 35-40 | 40-60 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| share % | 0.8 | 1.4 | 2.7 | 3.2 | 3.4 | 4.2 | 4.2 | 3.8 | 2.8 | 2.2 | 1.4 | 0.6 |

  So the range is wider than the brief's 12 to 30 degrees: it starts near 6.
- (R) Teanaway basin, Washington: earthflow slopes peak at 10 to 15 degrees; earthflows have a wide head scarp and toe, a narrow transport zone, and levees or shear zones at the edges (Schanz and Colee 2022, https://doi.org/10.5194/esurf-10-761-2022).
- (E) Shares by ground: shale 1, lake beds 0.45, till 0.35, limestone 0.08, hard rock 0.04 of the ranks. Only colluvium (0.25) is set from the table above. The state geologic map was not joined with the polygons: that would measure the rest.
- (E) Soil slumps: only in hollows or within 4 to 20 m of a channel, 10 to 40 degrees. No published density was found in the time available.

## Relief
320 m windows inside mapped slides, 1 m cells, minus the surface through their 32 m means (Catmull-Rom), inner 192 m.
Octave k is the RMS of block means of side 2^k m against 2^(k+1) m.

| split | slide, E N | oct 1, 2, 4, 8, 16 m | slope quantiles 10, 25, 50, 75, 90, 99% |
|---|---|---|---|
| fit | 16285, 444880 4498590 | 0.122 0.230 0.416 0.679 1.048 | 3.9 6.4 10.0 15.1 20.5 31.1 |
| fit | 10257, 442750 4467200 | 0.070 0.126 0.232 0.415 0.793 | 2.4 3.9 6.0 8.7 11.6 17.1 |
| fit | 16298, 434550 4503200 | 0.073 0.136 0.240 0.364 0.608 | 1.3 2.3 4.3 7.8 12.4 25.4 |
| fit | 16298, 434700 4503100 | 0.086 0.154 0.280 0.473 0.910 | 1.9 3.2 5.5 9.6 14.8 24.4 |
| fit | 16291, 433330 4509670 | 0.106 0.200 0.354 0.599 0.840 | 1.9 3.3 5.6 9.2 15.7 39.7 |
| fit | 16304, 433370 4498360 | 0.103 0.195 0.351 0.603 0.955 | 2.0 3.6 6.3 10.9 18.1 33.0 |
| test | 11919, 438800 4428470 | 0.065 0.111 0.189 0.307 0.532 | 2.0 3.3 5.3 7.7 10.4 16.4 |
| test | 16284, 446100 4498300 | 0.113 0.209 0.368 0.616 0.990 | 3.2 5.5 9.0 13.5 19.5 29.4 |
| test | 16290, 432920 4509240 | 0.058 0.100 0.167 0.267 0.420 | 1.8 3.0 4.9 7.1 9.5 14.4 |
| test | 16284, 446300 4498600 | 0.113 0.215 0.400 0.705 1.189 | 3.1 5.4 8.8 13.2 19.3 31.3 |

What this says (M):
1. **A mapped slide is not rougher than its surroundings.** At 14 to 30 degrees its octaves up to 4 m are 8 to 22% lower than the unmapped ground of the same slope. What makes a slide is form (scarp, lobes, creases), not amplitude. Only at 6 to 10 degrees is it rougher (16 m octave 0.46 against 0.37 m).
2. **Old and fresh slides differ by the same factor in every octave** (16285 against 11919: 1.9, 2.1, 2.2, 2.2, 2.0). Linear diffusion would take the short waves first. Roots, animals and rain keep renewing them, so the code lowers all octaves together with age and only widens the breaks in slope.
3. **Slopes across the fall are steeper than along it** (along over across 0.44 to 0.98 in 12 of 13 windows, 1.27 in one). Cross ridges are not what dominates an old slide. Lobes and drainage lines are.
4. Hillshades show 15 to 40 m hummocks with rounded tops and sharp creases, in patches, with smooth ground between.

(R) Law for age: the standard deviation of slope in a 15 m window (which suits the hummock wavelength there) falls with age as t = 3,519,500 exp(-1.3976 R), t in years, R in degrees (LaHusen et al. 2016, Geology 44(2), https://wpg.forestry.oregonstate.edu/sites/default/files/seminars/Geol%202015%20LaHusen.pdf). That is 6.3 degrees at 500 years, 4.1 at 12,000: a factor of 1.6. It was calibrated on glacial sediments in Washington, so only the size of the range is used here. The code's range, 1.05 to 0.40, is wider (2.6), to cover the spread of the windows above (E).

## Generator
Bodies are ellipses in cells of level 14 (300 to 800 m long), 16 (80 to 200 m) and 18 (18 to 45 m), one per cell, along one of eight hashed directions. A body shows where the fall is within about 45 degrees of its direction and its hashed rank lies under the place's susceptibility. Inside: head scarp, back-tilted blocks, hummocks (five octaves of gradient noise on grids turned by 3-4-5 triangles, each bent by the one above), cross ridges, levees, toe front. Heights of scarp, blocks, ridges and levees are (E); the hummock heights were set on the fit windows.

`weight` holds the rarity: 1 in a body, 0 outside. Other landforms should give way by (1 - weight).
Where bodies lie does not follow the layer seed, because `weight` is not told it.

## Results
(M) 01:13, twelve made slides of all ages on a plane against the geometric mean of the four test windows. Margin, set before the first run: a factor of 1.4 (one measured slide differs from the next by 1.25 to 1.6).

| | oct 1, 2, 4, 8, 16 m | slope quantiles 10, 25, 50, 75, 90, 99% |
|---|---|---|
| made | 0.096 0.181 0.319 0.472 0.582 | 2.6 4.5 7.6 11.6 16.0 26.2 |
| lidar, test | 0.083 0.149 0.261 0.434 0.716 | 2.4 4.1 6.7 9.9 13.9 21.6 |
| ratio | 1.15 1.21 1.22 1.09 0.81 | 1.08 1.10 1.12 1.17 1.16 1.21 |

- The parameters were tuned while the test ratios were on the screen, so this is agreement, not a blind prediction. The test windows are two smooth old slides and one rough one used twice.
- Share on colluvium: 3.9% at 13.5, 20 and 28 degrees (mapped 3.4, 4.2, 2.8), 0.5% at 37.5 (1.4), 0 at 1.5 and 45 (0.8, 0.6). Shale at 20 degrees: 19% (E).
- Cell mean within 0.02 m; no jumps; RMS 0.66 m outside the lidar and 0.009 m where 1 m pages exist (rule of band-30-10).
- bind-seams' contract test on real cell shapes and all six faces: PASS, -O0 and -O3 same bits.
- Cost: 1.4 to 1.6 us inside a body, 0.06 us where nothing can slide. At most 27 + 27 hashes for the bodies and 24 for the noise.
- Each of the five tests was seen to fail on a wrong value.
- By eye (hillshade): lobes and creases are the right size, but look rounder and more worm-like than the lidar, and drainage lines are missing.

## Tried
- Ellipses with concentric blocks and ridges, straight grids: looked like a fingerprint. Reverted.
- Domain bend of 34 m on a 51 m grid: the outline folded over itself and tore into islands. Now at most 13 m.
- Hummocks as four octaves with a constant ratio: right octaves, but a gravel look. The lidar has smooth ground between creases. Now most height sits in the 51 and 26 m grids and the small octaves come in patches.
- Creases from |noise| on straight grids: plain straight lines along the grid diagonals. Cured by bending each octave by the one above.
- Soil slumps with levees, twice as long as wide, in every susceptible cell: closed lens shapes scattered everywhere. Now no levees, about as wide as long, 0.3 of the cells: about 3% of wet shale and under 1% of wet colluvium (derived from sizes, not measured).

## Open
- Shares by ground from the state geologic map (point in polygon, about 1 hour).
- Slides the 30 m data already shows get their fine relief only where a hashed body happens to lie. A mask from the inventory polygons (generated data page) would put it exactly there. `raw` could take it as a field of `Site`.
