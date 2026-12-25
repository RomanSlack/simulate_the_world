# Badlands: lane form-badlands, 2026-12-25

Code: `layers/terrain/src/landforms/badlands.rs`. Measuring: `layers/terrain/tools/landform_badlands.py`. Hash stream 26.

## Is there any in our lidar? No.
Ran: 128 m windows in all 0.5 m foothill and steep tiles, every second window of the four 1 m tiles, median slope 26 to 50 degrees, 4,500 windows. Ranked by relief of 4 to 16 m waves left on the 32 m surface. The best 32 are all rock faces, cliffs and couloirs in a hillshade (my eye, once). So **no lidar test window exists**, and everything below rests on two papers about other places. The nearest real badlands are in Mancos Shale near Caineville, Utah, outside our tiles.

## Numbers
| What | Value | Kind |
|---|---|---|
| Hillslope angle, high relief | "virtually all" 36 to 46 degrees | read, Howard 1997 p. 218 |
| Angle against slope length | about 19 degrees at 10 m, 31 at 20 m, 38 at 40 m, 41 beyond 100 m | read off Howard figure 5 by eye |
| Drainage density against relief ratio r | rising line 167 r^0.384, falling line 56 r^-0.623 km/km2; points 40 to 165 for r 0.3 to 0.6 | read off Howard figure 6 by eye |
| Divide width | under 0.5 m (high relief), 1 to 2 m (low relief) | read, p. 218 |
| Regolith | 10 to 25 cm of shale chips under a 3 to 5 cm crust | read, p. 217 |
| Mean slope, Draix marl badlands | 33 degrees | read, Thommeret 2010 |
| Relief ratio of a plane | 2 x slope (relief in a 150 m circle over 75 m) | derived |
| Threshold 25 degrees at low relief, 40 at high | between the two angles above | estimate |
| Weight: bare shale 1, bare lake clay 0.5, fades out from 1,900 to 2,400 m | | estimate (Caineville lies at 1,500 m, 125 mm of rain) |

Howard, A. D. 1997, Badland morphology and evolution, Earth Surf. Process. Landforms 22, 211-227. Thommeret, N. et al. 2010, Extraction of thalweg networks from DTMs: application to badlands, Hydrol. Earth Syst. Sci. 14, 1527-1536.

## Law and generator
Slopes stand at the threshold angle, so height is distance to the nearest channel times a fixed wall slope; density of the channels then sets the relief.
1. One node per level-19 cell; its outlet is the neighbour with the best drop, moved by chance. This gives a branching net with 68 km/km2.
2. Hollows start in 60% of the level-20 cells and run to the nearest main channel, with half the wall slope as bed slope.
3. Where relief is high the hollows hang higher and disappear: density falls, slopes get longer, as in Howard's figure 6.
4. The wall slope is what the ground's own fall leaves of the threshold (squares add up).

## Results (ran, on tilted planes)
| Slope of the ground | Channels, km/km2 | Howard | Mean slope | Walls in 36 to 46 degrees |
|---|---|---|---|---|
| 0.17 | 94 | 110 | | |
| 0.30 | 89 | 77 | | |
| 0.35 | | | 34.8 | 61% |
| 0.45 | 74 | 60 | 35.6 | 54% |
| 0.60 | | | 36.7 | 52% (31% flatter, 17% steeper) |

Margins, set before the results: a third for density (scatter of Howard's points), half of the wall ground inside 36 to 46 degrees, mean slope 33 +- 4. Howard says virtually all slopes are inside, so half is a weak pass: walls that face up or down the fall are too flat or too steep. The first version had 49% at slope 0.60 and missed; a softer change of outlets, made to remove steps, brought it to 52%.

Contract runner of bind-seams (240 places, real cell metrics, all faces): seams, zero mean, same bits, jumps and cube edges pass. It still objects to one thing: 0.001 more gradient moves the ground by up to 0.17 m at the worst of 400 places (limit 0.05), where a channel is about to change its outlet.

Cost: 49 + 9 + 4 hashes, about 70 square roots for the net and one per channel and hollow nearby; 4 to 5 us per call on pod 8 (EPYC under load 190), twice what form-sum asked for.

## Not proven here
- Octave relief: no published numbers found, so ours (0.30, 0.53, 0.85, 1.00, 0.45 m at 1, 2, 4, 8, 16 m blocks) are unchecked.
- Junction angles, hollow share 0.6, main net against hollows: estimates that only their sum (density) checks.
- Laid on the 32 m surface of three grassy lidar hillsides (picture `form-badlands-02.jpg`: coarse, ours, lidar) it reads as badlands to me; the lidar there is no badland, so that is a look, not a proof. Short scars stay where the fall turns within a few metres.
- Rills under 2 m (Draix plots) and the popcorn crust are below the page cells and not drawn.

## Tried
- One net per level (19 or 20), chosen by slope: parallel pleats and a patchwork where the level changed. Dropped.
- Side net that follows the walls of a level-18 net: good shapes, 18 us per call and cliffs of several metres where outlets flipped. Dropped.
- Hollows that join the main net directly: kept. 3 x 3 main cells left steps up to 0.7 m, 5 x 5 have none.
