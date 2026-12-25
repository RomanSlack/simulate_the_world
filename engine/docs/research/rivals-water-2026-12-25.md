# Water edges and snow: what each rival solves, and one source for both

port-water, 2026-12-25, state of 00:35, builds 01:20. Read: branches, ADRs, logs, notes, blind verdicts. Nothing rendered here, no picture judged here. "Ran" marks what was computed.

## Answers first

1. **Water: yes, one rule, but not one table yet.** Trunks, crowns and the ground's rim can all ask "how far from a creek, how high above a lake" now (written on this branch, not compiled yet, see below). The full shore field of `water-edge-b2` adds distance, stones and drift line, but only for lakes above 2,000 m. Creeks can join it when `form-creeks` cuts their beds into the terrain: until then "height above the water" is not a property of the drawn ground there.
2. **Snow: yes for cover, slopes and melt; not for snow on branches.** One thickness in metres (`water-snow-b2`) can replace the ground's noise rule, the slope rule, the grass burial depth and the light from below. Snow on twigs follows days since the fall, wind and thaw, and stays its own state. The measured snow line then checks the result; it should not be painted in as a line.

## Water: who asks what

Rules on the swarm branch with bundle-water (c39c74fa) before this branch.

| Reader | Its own rule | Fault |
|---|---|---|
| lakes.slang (the picture) | drawn ground under the month's level, not the slope below an outlet | the reference |
| conifer tree map, near and far | none for lakes; creeks asked at the cell centre, up to 3 m from the trunk, and never on rock | trunks in tarns in the far map |
| near conifers, alpine.rs add_islands | 1.05 m under to 0.7 m over the level **of the month** | the band moves by 0.7 m between June and October: trees come and go with the season, and near and far differ |
| broadleaf trees, near shrubs | creeks and pools only | no lake test |
| shore willows (trees-broadleaf shore.rs) | 0.03 to 2.2 m over the month's level | belt moves with the month; ground that is NaN (= water) switches it off |
| grass (lib.rs) | two rules: under the level, and under the level + 0.1 m; no outlet test | two edges, bare slope below an outlet |
| flowers (place.rs) | under the level + 0.05 m; no outlet test | test-water repairs the outlet |
| alpine ground | fades in from 0 to 0.5 m over the month's level | rim moves with the month |
| loose stones (view-lake ShoreFn) | -0.62 to +0.55 m | right idea, own noise |
| far shrub crowns (shrubs.slang) | none, 38 m cells | oaks across wide creeks that vanish near by; still open |

A tarn's level is 0.7 m higher in June than from October to April (region.json).

| Branch | Solves | Verdicts | Keep |
|---|---|---|---|
| view-lake | which trees and shrubs ring a tarn, stony rim | new, clearly (981804065); shore new, clearly (981824506) | species, willow belt, stone cover |
| water-snow | the water: glints, foam at stones, no paint on leaves, clear water | clear water new, by far (981835455) and clearly (981835457) | all of it; it owns the surface |
| canyon | belt by distance and height along creeks | belt new, by a wide margin (981784302, 981784304); gravel new (981790503, 981790505) | the niche table: each species has a band in distance and height |
| wetland | the same for the Jordan and marsh pools | see its log | its field for the valley |
| test-water | one creek and pool rule, tests on real data, asked at the trunk | none needed | the tests and `keep_out` |
| water-edge-b2 | signed distance to the water line, bare height, drift line, stones, wet band from the pixel's own height | none yet | the field, for lakes |
| form-creeks | beds cut into the terrain | none yet | what creeks need to join the field |

They share: level by place (water-lakes `surface_h`), level 22 or 24 ground, hashes on the cube lattice. They do not share the high stand, which each guesses.

**Combined version:** water-lakes and water-rivers own the level and the high stand. `Region::reaches` and the rivers' distance give the yes or no for roots at any distance. The shore field, built from the same two, serves what needs distance within 9 m of the line. canyon's niches read the same pair (distance, height). View-lake's rim cover and b2's stones are the same stones: one of the two, by a blind pair. With b2 on, ShoreFn stays off, as b2 already does.

Found on the way: with b2's field on at 2cac9589, the willow belts disappeared (NaN ground). b2 found and fixed the same at 00:28 (0ea0a17e), this branch in 1117ac60; the two edits meet in shore.rs, either is right. canyon plants dogwood and willow to 0.7 m inside the water on purpose; a rule for all roots must leave that belt its own band.

## Snow: who asks what

| Reader | Its own rule | Against measurement |
|---|---|---|
| ground (snow.slang) | share F of the 1 km cell, spread by noise; 80% shed from 40 to 60 degrees | no aspect inside a cell; at 55 to 60 degrees 31% cover, measured 80% (10 m pixels) |
| grass | depth of the cell at the camera, for every blade | buried by the mean depth also where the ground shows a bare patch |
| near shrubs | on or off by depth > 0 (winter repairs it) | |
| light from below on trees, twice | 1 - exp(-depth / 2.8 cm), worked out again | see next table |
| lake mirror | measured share, without a running storm | dark mountains under white peaks in a storm (audit-snow, by reading) |
| alpine ground | a threshold by day of the year | July repaired by alpine 3d5f8eca with scout-snowline's areas; winter still a quarter of the real cover |

Ran (pod, all cells 40.4 to 40.9 N, 112.2 to 111.4 W of the built fields): share of ground the light from below assumed, against the share the ground draws.

| Depth | 2026-12-07 ground / assumed | 2012-05-10 ground / assumed |
|---|---|---|
| 2 to 5 cm | 0.36 / 0.78 (904 cells) | 0.14 / 0.65 (17) |
| 5 to 10 cm | 0.57 / 0.91 (2,273) | 0.34 / 0.92 (16) |
| 10 to 20 cm | 0.78 / 0.99 (1,028) | 0.59 / 0.99 (42) |
| over 50 cm | 1.00 / 1.00 | 1.00 / 1.00 |

January and February 2013: equal within 0.05 at every depth.

| Branch | Solves | Verdicts | Keep |
|---|---|---|---|
| scout-snowwater (lay field) | where in the cell: shelter, hollows, sun | peak new (981793642); fresh snow on the valley old (981793647), cause found, repair fe44c1bc not rendered | its grids, sun and wind terms: b2 uses the same code |
| water-snow-b2 (thickness) | how much: mass moved by wind, shed from walls onto fans, melt; cover follows | new, modestly (981834147): bare walls, fans at the foot; summer grass still shows through | the thickness and its area-mean mips |
| winter | plants in snow, unloading over days | foothill new, by far; Olympus and valley new, modestly | all of it: branch load is not ground depth |
| scout-snowline | the measurement | | the test, below |

b2 since 5d4772ff (00:30) stands on the tip e08097b9, is on by default and keeps slides in shaded clefts in summer.

They share: the three nested grids (4, 12, 36 m), the bake worker, the drift octaves. b2 contains the lay code, so taking b2 takes both; taking both branches merges the same file twice.

**Combined version:** b2's thickness for the ground, lay's flat-ground repair is then not needed (b2 has no ranking), winter for the branches, `ground_share` for everything that only needs the share. Its input must then change from F to b2's own mean cover: near the eye b2 covers more than F on purpose, so F would make trees over 4 cm of snow too dark from below. Grass should read the thickness at its root instead of the camera's (b2's grid, mip 0): not done, it changes grass.slang and needs a look. Alpine's threshold should end where a snow field exists: from November to May the field, in summer the threshold.

**Two disagreements the numbers cannot settle here**
- Cover for a given depth. b2 buries ground roughness of 1.5 cm, so 4 cm covers 99%. Satellites see 14% at 2 to 5 cm and 52% at 10 to 20 cm in 1 km cells (winter fit tanh(d / 0.26 m)). b2 explains the gap with plants, at most 0.3. That cap leaves 4 cm at about 0.7 from afar, twice the field's 0.37. Test: b2's mean cover from 1 km up against F, as its own ADR asks.
- Slopes. b2 holds 2.5 m at 35 degrees and 4 cm at 60, measured cover at 60 to 65 degrees is 69% in a median late winter scene. Cover on 0.30 m ledge roughness is then about 0.1. The measurement is for 10 m pixels, so compare b2's 12 m grid, not single walls.

**Tests for one snow, from scout-snowline**
- North minus south cover at 2,200 m: near 0.13 on day 55, near 0.27 on day 80. b2 and lay start melting at day 75 (`Season::new`), so day 55 fails by construction: start at day 40 to 45.
- Half of the open ground bare at 2,800 to 3,000 m: 6 June on north, 21 May on south slopes.
- Snow above 2,900 m on 15 June 8.6 km2, on 15 July 0.04 km2 in a median year.

## On this branch

State 01:20: none of these commits has been compiled or tested, and nobody has seen their pictures.

| Commit | What | Changes a picture |
|---|---|---|
| 1117ac60 | NaN ground counts as water for the willow belt | only where creeks or the shore field meet a lake |
| 50ab89bb | `LakeBody::reaches`, `high_h`; conifers near and far, broadleaf trees and near shrubs ask it; alpine rim, islands and willow belt use the high stand | lakes in all months; near ground in June unchanged |
| 089dadd7 | `ground_share`: trees and the lake mirror read the ground's share | thin snow (December 2026, May 2012); storms over lakes |

`STW_LAKE_ROOTS=0` gives the old placement. The snow commit has no switch: revert it alone if a looker prefers the old light.

## Order of landing

1. test-water, then this branch (engine.rs meets on the conifer and shrub `keep_out` lines).
2. water-edge-b2 after its blind pair and reviewer 3's two flight faults; it can then drop `drowned`.
3. winter, then water-snow-b2 once its valley and summer pairs are seen; scout-snowwater's lay field only if b2 loses.
4. Creeks in the shore field after form-creeks.
