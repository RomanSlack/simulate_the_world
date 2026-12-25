# Cover pattern of the Wasatch front: shares, grain, borders

scout-coverpattern, 2026-12-25. What the engine should change, in order of evidence:

1. `TOPO_CONCAVITY` 1.2 to about 0.2 (shrubs `lib.rs:63` and its shader input). Inside a 38 m block real brush hardly follows 12 m hollows; ours does: 2 to 4 times too strongly on Olympus, and at Red Butte the real effect is near zero.
2. With it `EDGE_HALF_WIDTH` 0.35 to 0.15, `THICKET_COVER_IN` 0.92 to 0.97, `OCT_EXPONENT` 0.2 (as `view-foothills-2` tries). Borders then fall from 80 to 20% cover in 4.7 m, as measured. Change these four together: lowering concavity alone makes the fit worse. The exponent alone already brings the border to 4.7 to 6.6 m.
3. Outside the lidar box (north of 40.735 N) give woody cover an aspect term: measured green is 0.91 on north and 0.53 on south slopes; the engine's fallback cover is one number per community, so aspect enters only through which community grows there.
4. `slope_cover` puts its driest side at azimuth 217 deg. Measured: 173 deg (Olympus) and 188 deg (Red Butte). Use plain south.
5. Lone conifers belong in the brush: half the evergreens below 2,300 m stand 8 m or more from the next one, and spacing is near random, not clumped.

Nothing here was rendered. The engine side is a numpy port of the rule, not the shader (see Limits).

## Windows, data, classes

- **Olympus**: UTM 12N E 433-436 km, N 4500-4502 km, 600 ha, 1,744 to 2,808 m. 1 m canopy heights from the 2013 lidar (`derived/geology/lidar_canopy/v2/chm1m`), 1 m ground.
- **Red Butte** (foothill): E 432-435 km, N 4514-4517 km, 886 ha with data, 1,648 to 2,209 m. NEON canopy and ground height, 1 m, flight of 2026-07, provisional (CC0).
- **Images**, both: NAIP 25 Aug 2018 (green mask), 19 Jul 2016 (alignment check), 28 Nov 2021 (evergreens, leaf-off), all put on 1 m. Lidar and image agree in place within 1 m (cross-correlation).
- **Green**: NDVI above the window's Otsu threshold (0.326, 0.339). **Tree**: green, canopy 6 m or more. **Tall brush**: green, 1.5 to 6 m. **Low green**: green, under 1.5 m (low scrub, forbs, resprouts). **Dry**: not green, NDVI 0.10 or more (cured grass, litter, thin scrub). **Soil / rock**: NDVI under 0.10; rock if rough (over 0.35 m) or steeper than 38 deg.
- **Check by eye**, 80 random points labelled before seeing the class: 6 lay in black shadow; of the other 74, 66 agree on green or not (89%). Soil against rock and dry against soil were not checked.
- **Shadow** reads as green. On Olympus 15% of the 2018 image is dark (33% on north slopes, 2% on south); on Red Butte 1%. "Green, lit" below leaves dark pixels out.

## Shares of map area, percent (measured here)

| Olympus | tree | tall brush | low green | dry | soil | rock | green, lit |
|---|---|---|---|---|---|---|---|
| all | 17 | 27 | 20 | 21 | 3 | 11 | 59 |
| N / NE | 25 / 29 | 28 / 33 | 30 / 21 | 14 / 13 | 0 / 0 | 3 / 3 | 75 / 76 |
| E / SE | 17 / 9 | 25 / 25 | 14 / 12 | 30 / 29 | 1 / 4 | 13 / 20 | 51 / 45 |
| S / SW | 7 / 10 | 21 / 23 | 11 / 14 | 28 / 26 | 4 / 7 | 28 / 20 | 38 / 45 |
| W / NW | 17 / 21 | 31 / 29 | 18 / 29 | 22 / 16 | 5 / 2 | 8 / 4 | 63 / 73 |
| slope 15-25 / 25-35 | 30 / 22 | 36 / 33 | 13 / 19 | 13 / 17 | 5 / 6 | 3 / 3 | |
| slope 35-45 / 45-55 / over 55 | 14 / 10 / 10 | 28 / 18 / 15 | 21 / 22 / 26 | 23 / 28 / 21 | 2 / 0 / 0 | 12 / 21 / 28 | |
| 1,800 / 2,000 m bands | 10 / 14 | 47 / 37 | 17 / 19 | 17 / 18 | 3 / 4 | 6 / 7 | |
| 2,200 / 2,400 / 2,600 m | 16 / 22 / 19 | 27 / 17 / 10 | 20 / 23 / 22 | 23 / 21 / 24 | 3 / 3 / 4 | 11 / 14 / 22 | |
| draw / side / spur | 17 / 20 / 10 | 29 / 30 / 19 | 22 / 20 / 21 | 19 / 19 / 26 | 2 / 4 / 3 | 10 / 8 / 21 | |
| spur, north half / south half | 17 / 3 | 24 / 13 | 30 / 11 | 21 / 31 | 1 / 4 | 7 / 38 | |

| Red Butte | tree | tall brush | low green | dry | soil | rock | green, lit |
|---|---|---|---|---|---|---|---|
| all | 21 | 37 | 11 | 23 | 7 | 1 | 69 |
| N / NE | 19 / 29 | 53 / 49 | 21 / 14 | 8 / 8 | 0 / 1 | 0 / 0 | 91 / 91 |
| E / SE | 28 / 17 | 36 / 33 | 8 / 8 | 23 / 31 | 6 / 10 | 0 / 0 | 71 / 59 |
| S / SW | 14 / 19 | 31 / 29 | 8 / 8 | 31 / 30 | 16 / 14 | 1 / 1 | 53 / 57 |
| W / NW | 21 / 23 | 35 / 45 | 11 / 15 | 28 / 15 | 4 / 1 | 2 / 0 | 67 / 83 |
| slope 0-15 / 15-25 | 39 / 27 | 26 / 32 | 11 / 11 | 18 / 22 | 6 / 8 | 0 / 0 | |
| slope 25-35 / 35-45 | 18 / 13 | 38 / 48 | 10 / 15 | 25 / 20 | 8 / 2 | 0 / 2 | |
| 1,600 / 1,800 / 2,000 m | 29 / 25 / 11 | 34 / 36 / 41 | 14 / 9 / 12 | 18 / 21 / 28 | 4 / 8 / 7 | 1 / 1 / 0 | |
| draw / side / spur | 51 / 18 / 5 | 29 / 40 / 34 | 6 / 10 / 19 | 10 / 24 / 32 | 2 / 8 / 10 | 1 / 0 / 1 | |

Elevation bands start at the height given and are 200 m tall. Position: height against the mean of the 101 m square around the point; below -4 m is a draw, above +4 m a spur.

## Grain (measured here)

"n" counts patches (4 m2 or more); "by area" is the size that half the covered area lies above.

| Quantity | Olympus under 2,300 m | Red Butte | Method |
|---|---|---|---|
| Brush patches where cover is 15 to 45%, m2, n 10/50/90% | 5 / 14 / 93 | 4 / 12 / 83 | green mask, 3x3 median, 4-connected |
| same, by area 50% / 90% | 171 / 1,509 (15 m wide / 44) | 271 / 3,281 (19 m / 65) | equal-area diameter |
| Openings where cover is 55 to 85%, m2, n 10/50/90% | 4 / 12 / 86 | 4 / 12 / 79 | as above |
| same, by area 50% / 90% | 593 / 7,905 (27 m / 100) | 919 / 9,049 (34 m / 107) | 59 and 64% of open area in openings over 300 m2, 4% under 10 m2 |
| Border, 80 to 20% cover, m, 25/50/75% | 1.4 / 4.7 / 12.5 | 1.4 / 4.7 / 12.5 (canopy height: 0.8 / 2.2 / 4.7) | logistic fit across a 9 m wide strip, 1,100 to 2,000 borders between ground over 80% and under 20% |
| Cover against 12 m hollows inside 38 m blocks: ridge over 1 m / 0.5-1 / flat / hollow 0.5-1 / over 1 m | -.16 / -.06 / 0 / +.04 / +.06 | -.03 / +.03 / -.02 / -.02 / -.06 | departure from the block's mean cover |

**Conifers** (Olympus, November image, sunlit ground only, which is mostly not north facing; canopy tops 5 m or more, 5 m search window):

| Quantity | Value |
|---|---|
| Evergreen share of sunlit tops, 5-8 / 8-12 / 12-18 / over 18 m tall | .39-.50 / .59-.70 / .86-.91 / .93-.97 at 2,100 to 2,500 m |
| Evergreen tops per sunlit ha | 16 to 25 in every 200 m band |
| Distance to the next, 10/50/90% | 5 / 8.1 / 16.4 m below 2,300 m; median 27 m at under 5 per ha, 12 m at 5 to 15, 9 m at 15 to 40, 7 m at 40 to 100 |
| Against random placing at the same density | 29, 15, 9, 6 m: no clumping of tops. The window hides pairs closer than about 4 m |
| Trees linked at 7 m | 67% alone, 31% in groups of 2 to 4, 3% in 5 to 20 |
| Clumps of evergreen crown (gaps under 4 m closed) | diameter 4.9 m by number, 10.8 m by area; 24% of the area in clumps over 300 m2 |

**Dark bands in draws** (width of canopy over half cover across the channel, 9 m strip, 25/50/75%; "beside" is 30 to 50 m to the side; cut off at 161 m):

| Channel | canopy over 3 m | canopy over 6 m |
|---|---|---|
| Olympus, 4 to 20 ha above it | 10 / 20 / 38 m, there in 80% (beside 73%) | 5 / 11 / 19 m, 33% (40%) |
| Olympus, over 20 ha | 12 / 30 / 57 m, 93% (68%) | 7 / 13 / 23 m, 50% (29%) |
| Red Butte, 4 to 20 ha | 38 / 78 / 122 m, 91% (69%) | 13 / 38 / 75 m, 75% (42%) |
| Red Butte, over 20 ha | 44 / 86 / 118 m, 90% (75%) | 15 / 37 / 77 m, 83% (63%) |

So a dark tree band marks foothill creeks. On Olympus only the large draws have one; smaller chutes are no darker than their sides.

**From papers**: ten oak clumps in Red Butte Canyon, 1,660 to 1,790 m, June 2013: 7.2 to 18 m across, mean 12.6; 29 to 198 m2, mean 110; 9 of 10 one clone ([Chalmers and Nadkarni 2015](https://static1.squarespace.com/static/64f75e517b740a22ea513528/t/664e4fdf1c67156ebb5fe7a6/1716408287475/chalmers+and+nadkarni++2015.pdf), Table 1). They chose clumps of about 20 to 50 m along a 500 m transect, so the 28 to 107 m "between clumps" is the spacing of their sample, not of oak. The same paper cites Kumar and Rogstad 1998 (Colorado, not read here): clumps 1 to 20 m, rarely over 50.

## Against the engine (code at swarm/shrubs 74892b65)

The rule was fed the real 38 m cover, so only the pattern inside a block is compared. Ranges are two noise seeds and both windows, image mask.

| Quantity | Real | Engine now | With the four changes |
|---|---|---|---|
| Cover shift, ridge over 1 m / hollow over 1 m | -.16 to -.03 / -.06 to +.06 | -.35 to -.28 / +.23 to +.25 | -.07 / +.05 (at 0.15) |
| Border 80 to 20%, median | 4.7 m | 9.1 m | 4.7 m |
| Variance of cover at 1 to 32 m | .056, .057 | .045 to .046 | .049 to .050 |
| Spectrum error (sum of squared logs), image / canopy height | 0 | .30 to .49 / .73 to .75 | .31 to .42 / .30 |
| Openings, width by area | 34 to 51 m | 33 to 50 m | 40 to 53 m: fine before and after |

- **Cover fed on Olympus** (1,564 cells in the shrub zone): image green 0.68, engine 0.58, or 0.67 with the lidar's over-6 m share, so `ZONE_CLOSE` 0.8 is right on average. Where the lidar holds 0.2 to 0.35, the image has 0.63 (median) and the engine 0.43: low green the 2013 lidar missed. Whether it is shrub or forb is not known; `slopes` may be the right layer for it.
- **Fallback cover** (`shrubs/src/lib.rs`, `forms_table`): one value per community; all of Red Butte lies outside the lidar box.
- **`slope_cover.slang:93`** (swarm/slopes): `dot(n, -0.80 * north - 0.60 * east)`. Its strength was not compared.
- **`trees-conifer` `map.rs:273`** (swarm/conifer-a): trees gather in bands by hollows at 8, 30 and 100 m. The map was not run here. `scout-succession` measured that landform explains 1.6% of tree places inside a 36 m block, which agrees with the brush result.

## Limits and what was not found

- The port uses its own noise seeds, 1 m lidar ground, a flat 2 m crown lattice and the near-view ring of 12 m. It leaves out the rock mask, conifer groves and distance filtering. Shader numbers can differ; the hollow effect is large enough that I expect it to hold, but it is not proven in a render.
- Rock ribs cause part of the real ridge effect on Olympus, so 0.15 to 0.3 is an upper range for brush.
- One summer image, two windows. No spread between mountains.
- NLCD was not used: 30 m pixels cannot show grain. No paper with Wasatch cover by aspect was found; Ehleringer et al. 1992 (Red Butte) was searched as text and gives none. The FEIS page on Gambel oak refused access.
