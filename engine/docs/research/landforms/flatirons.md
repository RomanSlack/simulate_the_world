# Flatirons, dip slopes and hogbacks (form-flatirons, hash stream 23)

Code: `layers/terrain/src/landforms/flatirons.rs`. Measuring: `layers/terrain/tools/flatirons_{view,measure,steps}.py`.

## Process and law
Where the ground lies near a bedding plane, a hard bed is stripped bare over tens of metres and runnels down the dip cut it into plates. The generator does the two things in that order:
1. Runnels (V sections along the dip) lower the coarse surface.
2. The cut surface is moved onto the nearest bedding plane, and what is left of the fall goes into the plate's edge.

The outline of a plate is then the line where a cut surface meets a plane (the "rule of V's"), not something drawn. On ground gentler than the beds the plates point up on the ribs and the notches point down; on steeper ground it is the other way round. Edge angle against the fall = atan(planes crossed per metre down the fall / planes crossed per metre across it): derived.
Hogbacks are step 2 alone on gentle ground: spacing = bed thickness / sin(dip - ground slope) (derived); the plate side is held to 33 degrees.
Read (encyclopedia, no numbers): streams at regular spacing cut a hogback into flatirons along the strike (Wikipedia, "Flatiron (geomorphology)"). Read as an abstract in search results only (the page refused the fetch): Ward 2019, Lithosphere 11(5), 697, steeper beds are more likely to form strike valleys.

## Beds
Dip, direction, thickness of the sets, hash stream and home cell are those of `ledges.rs` (quartzite 52.7 toward 340.1; limestone 18 toward 350), so beds have the same number and thickness. **Not the same to the metre:** ledges bend their planes by up to 0.30 of a set's thickness, plates by 0.05, because bent planes make no flat slabs.
Measured here: the flat facets on the Olympus dip slope lie at 46 to 49 degrees toward 342 (search grid 3 and 5 degrees), 4 to 7 degrees gentler than 52.7. Not changed: one source for all lanes. Worth a look by the lane that owns the attitude.

## Measured (USGS 3DEP 1 m, 2023, tile x43y451; 256 m windows, UTM 12 N)
A search of tiles x43y451, x43y450 and x44y450 for bare planar ground found **one** true bare dip slope: the north-west side of Mount Olympus, E 433700 to 434700, N 4501300 to 4502000. Everything else planar is soil. So fit and test windows are neighbours on one mountain, and nothing here tests another rock or dip.
All numbers: only ground where the weight passes 0.5, and with the 32 m surface (quadratic B-spline of block means) taken out of both.

| | slopes at 10, 25, 50, 75, 90, 99% | relief at 2, 4, 8, 16, 32 m, m | RMS slope along, across the fall | within 10 deg of the beds |
|---|---|---|---|---|
| fit lidar (433740 4501420; 433822 4501544) | 34.0 39.5 46.0 50.1 55.7 71.6 | .40 .70 1.18 1.93 3.05 | .43 .61 | .31 |
| fit, generated (3 seeds) | 22.2 30.6 43.3 50.2 55.2 67.0 | .35 .60 1.00 1.68 1.38 | .42 .50 | .21 |
| **test lidar** (434302 4501448; 434560 4501388) | 35.8 42.8 48.9 55.4 62.3 72.8 | .42 .75 1.21 1.78 2.70 | .46 .65 | .39 |
| **test, generated** (3 seeds) | 34.9 44.2 50.2 54.3 59.4 69.1 | .39 .68 1.16 2.00 1.62 | .42 .60 | .32 |

The fit windows lie wholly in the fit square (433, 4501), the test windows in (434, 4501); no two test windows overlap.
Runnels on the bed (lows of 0.5 m or more against a 33 m mean, lines 6 m apart): median spacing 21 to 24 m in fit, 22 to 25 m in test; median depth 1.4 to 2.4 m in fit, 1.9 to 3.1 m in test. The 33 m filter sets part of that spacing. Steps between plates: median 1.4 to 2.3 m; the largest tenth starts at 6 to 27 m, by window.

Margins (4 degrees, 25%) were set before the first run on test windows: two neighbouring fit windows differ by about 18% from their mean. The test windows had been seen as lidar pictures and in the first scan before that, and the generator was run on them in four versions: one before the last tuning (which was judged on fit windows only), one after it, and two that cured faults the contract found. All four passed.

## Misses
- **Relief at 32 m: 1.62 for 2.70 m (-40%).** Printed, not checked. Wider runnels or the 11 m beds at full strength would fill it, but both leave means of metres in the 32 m cells, and taking those out makes round bumps in a checkerboard (seen).
- Fit windows: the slope at 10% comes out at 22 for 34 degrees, at 25% at 31 for 39.5 (steps facing uphill make flats).
- **The picture is busier than the lidar:** real slabs stay clean over 50 to 100 m with few, long, straight edges; ours have more and shorter ones, neighbouring runnels line up into chevrons in places, and some round bumps remain. Picture: `live6/form-flatirons-01.jpg` (lidar, coarse, three seeds; test windows; light from north-east).
- Hogbacks on gentle ground and everything on limestone and shale: **estimates**, no lidar place found. Strength halved for that reason.
- The home test (`homes_join`) and every other test was seen to fail once on a wrong value: runnels 0.40 deep, no relief, mean left in, `lacks` left out, no blend between homes.
- `landform-contract` (random places, all faces): 2 notes left, both SmallChange: 0.001 more gradient moves the ground 5.5 and 9.6 cm (limit 5) on limestone.

## Cost
37 hashes and about 10 square roots per call (58 hashes within 15 m of a level-14 edge, about 12% of places); 1.1 to 1.7 us on the loaded pod.

## Tried
- 58 m runnels and the 30 m beds: cell means of metres, checkerboard after the mean is taken out. Dropped.
- Shallow runnels (0.11 of the spacing): steps ran across the fall like contour lines. 0.24 turns them down the dip.
- Thin beds (1.6 m) at 0.9: right numbers, but every slab striped. 0.45, with the 4.2 m beds nearly always whole.
- Smooth steps 0.35 of the ground's rate wide: up to 13 rise over run in places (contract). Straight ramps, sized for runnel sides of 0.7.
- After the hand-over: rounded ribs and fewer, deeper runnels (section to the power 1.5, depth squared) against the chevrons. Fewer chevrons, but the slope across the fall drops to 0.42 for 0.66 and the 4 to 16 m relief by a quarter against the lidar (one fit window), and the plates look melted. Reverted.
