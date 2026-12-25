# What happens where one level of detail hands over to the next

Things on the ground can go wrong in two ways: a stone, leaf or straw exists in the numbers but lies buried, floating or cut away, so nobody sees it; or the ground
changes brightness when things get too small to draw. It is worst within 60 m of the eye: small stones on steep scree (one in six buried, one in three floating) and
the ground between grass and under trees, which gets a third to a half brighter a few metres away. Fix first what is already tested and only waits for a picture and a
merge: the two ground floors, the height of small scree stones, and the light on distant rock.

State of 2026-12-25, 01:40. Collected by lane band-30-10cm from the nine band notes in this folder's branches and `/data/stw/swarm/live/NOTE-band-*`; nothing was measured again.

**How to read it.** Distances are for 1080 lines and 60 degrees, about 1 mm per pixel at 1 m. *Light step*: brightness after the handover over brightness before it, 1.00 is perfect.
*Against measured*: contrast or roughness drawn, over what lidar, soil survey or the shader's own fine samples say. **ran** = a CPU test or script, **read** = from the code,
**estimate** = judgement. **fixed** = the fix is on the named branch and **not merged** unless it says so; **open** = known, not solved; **clean** = looked at, nothing wrong.
"Not checked" means nobody looked. "None" in the sunk column means looked at and none found; "-" means the question does not apply.
Buried and floating stones are for a 33 degree slope; on flat ground the error is about a tenth. For relief and rock the light is against the near view.
**Two things won blind pairs in the engine: the soil stones, and rock grain with the 3 to 1 cm relief (rock at 1 m "new, clearly"; owner-ground a tie, no bare rock in view; vv014 unchanged). Every other fix here is judged by numbers alone.** Rock light needs three pieces together: agree-rock `0357bed7`, `5e9d695f`, and one more line for faces turned from the sun (they send back 1.13 to 1.16 of the right light without it, 0.99 to 1.01 with it; measured by xc-rock).

| Band | Thing | Handover | Sunk or floating | Light step | Against measured | Known | State | Branch, commit | Next step |
|---|---|---|---|---|---|---|---|---|---|
| 100 to 30 m | Relief in pages, inside the lidar | seen to 8.9 km | - | not checked | 1.00 to 1.01 | ran | clean | band-100-30 `1fb783931` | none |
| | Relief in pages, outside the lidar | same | - | not checked | 0.17 to 0.55 at 38 to 54 m; with the fill 0.85 to 1.18 on fit windows; the held-out ones miss: 0.60 to 0.68 and 1.3 to 1.5. Crests go from 1.0 m too low to 2.2 m too high | ran | open, half fixed, not wired | band-100-30 `1fb783931` | form-sum: picture behind its switch |
| | Ground colour outside the 64 km area | everywhere | - | not checked | nothing in this band | read | open | band-100-30 `1fb783931` | 30 m satellite colour for the region |
| | Rock blocks of 32 m (painted) | 7 to 15 km | - | at 17 km 0.89 to 0.94, sun behind 0.62 to 0.92; fixed 0.95 to 1.01 and 0.92 to 1.01 | pixel contrast 0.08 to 0.15, truth 0.14 to 0.18; fixed 0.11 to 0.18 | ran | fixed for lit faces | agree-rock `5e9d695f` | add the line above, picture, merge |
| | Grass patches of 70 m | not checked | - | not checked | not checked | read | not checked | band-100-30 `1fb783931` | compare with aerial colour |
| 30 to 10 m | Relief in pages, inside the lidar | 4 km (10 m wave) to 12 km (30 m) | - | not checked | power 0.92 to 1.00; two steep test tiles 1.2 to 1.3 | ran | clean | band-30-10 `a4cffb4da` | find which survey is wrong on those tiles |
| | Relief outside the lidar, steep | same | - | not checked | 1.5 to 3 times too rough on steep tiles, mostly soil; rock over 40 degrees 3 to 5 times too smooth | ran | open, fix sent | band-30-10 `a4cffb4da`, band-10-3 `23df246b1` | form-sum: smaller slope factor on soil only |
| | Rock blocks of 16 m (painted) | 3.6 to 7 km | - | as 32 m blocks | perhaps drawn twice, page and paint | read | open | band-30-10 `a4cffb4da` | picture pair without tilt at 16 and 32 m |
| | Lobes and tongues of talus | - | - | - | nothing drawn | read | open | band-30-10 `a4cffb4da` | form lanes |
| | Grass and brush stands of 18 m | not checked | - | not checked | not checked | read | not checked | band-30-10 `a4cffb4da` | compare with aerial colour |
| 10 to 3 m | Relief in pages, inside the lidar | 1.2 km (normals) | - | not checked | 0.86 of the 2013 survey at 4 to 5.7 m, 0.93 above | ran | clean, left as it is | band-3-1 `7e8d869ca` | none |
| | Relief outside the lidar | not checked | - | not checked | soil at 22 to 35 degrees 1.5 to 1.8 times too rough; rock over 43 degrees 2.4 to 4.5 times too smooth | ran | open | band-10-3 `23df246b1` | form-sum: weaker noise on soil, ledges and ribs on rock |
| | Rock blocks of 4 m (painted) | 0.9 to 1.8 km | - | at 3 km 0.93 to 1.00, sun behind 0.74 to 0.99; fixed 0.97 to 1.03 and 0.98 to 1.05 | contrast at 3 km 0.15 to 0.25, truth 0.23 to 0.31; fixed 0.18 to 0.28 | ran | fixed for lit faces | agree-rock `5e9d695f` | add the line above, picture, merge |
| | Colour of slopes with plants | not checked | - | not checked | contrast 0.08 an octave, only with `--materials`; aerial photos 0.22 to 0.30 for the band. That it ignores the relief is right | ran | open | band-10-3 `23df246b1` | plants in clumps |
| | Talus blocks of 4.6 to 9 m | cut at 3.5 km | none | not checked | cut while 1.5 to 3 px, 3 to 8 px at 2160 lines | read | open, fix sent | band-30-10cm `048981328` | shrink over the last 15 % |
| 3 to 1 m | Survey pages to noise | 250 m | - | not checked | 0.65 to 0.80 of the 2013 survey at 2 to 4 m, but 1.00 to 1.09 of the 2023 one, at other places. Filling it made the ground worse in all 26 test windows | ran | clean, left as it is | band-3-1 `7e8d869ca` | none; `STW_SURVEY_FILL` stays off |
| | Bare rock, 1 to 2.8 m | same | - | not checked | 0.50 to 0.65 of the 2013 survey (two places; no second survey can judge it) | ran | open | band-3-1 `7e8d869ca` | level 24 and 25 pages with steps |
| | Rock blocks of 1 m (painted) | 230 to 470 m | - | as 4 m blocks | cast no shadow on other things | read | fixed for lit faces, open (shadow) | agree-rock `5e9d695f`, band-3-1 `7e8d869ca` | add the line above, picture |
| | Talus blocks of 1.15 to 4.6 m | 0.5 to 3.5 km | none | 0.98 to 1 | too many: 3 % of full scree, measured sizes give 0.1 | ran, light an estimate | open | band-30-10cm `048981328` | boulders lowers the two largest sizes |
| 1 to 0.3 m | Noise in the mesh | from level 24, about 250 m | - | not checked | slopes 0.90; fans 0.41 and floors 0.24 at least | ran | clean on slopes, open on flats | band-1-03 `b00d0a69f` | none before stones are in |
| | Stones in soil | about 60 to 900 m | 35 to 65 % deep, on purpose | not checked (stony ground 3 % brighter with them) | none drawn, survey 3.3 %; with the patch 3.24 % | ran | fixed, not wired | band-1-03 `b00d0a69f` | boulders applies it, 0 on water |
| | Rock blocks of 1 m and 25 cm | 57 to 470 m | - | as 4 m blocks | 0.3 as height, 1.0 with the painted steps | ran | open | band-1-03 `b00d0a69f` | cliffs has the geometry |
| | Mounds under tussocks | - | - | - | nothing drawn, 3 to 7 cm in reality | estimate | open | band-1-03 `b00d0a69f` | a shared address for grass and soil |
| | Talus blocks of 0.3 to 1.15 m | 60 to 240 m, larger ones 230 to 910 m | none | merged 0.81 to 0.92 to 0.98; boulders 0.74 to 0.82 to 0.86 | 0.6 to 1.15 m: 15 % of full scree, measured sizes give 6 | ran, light an estimate | open | band-30-10cm `048981328` | boulders, with the size table |
| 30 to 10 cm | Soil stones, 6 to 25 cm | 14 to 56 m | before: 0 and 0.2 % of the ground seen in the two largest sizes, survey 7.7 each; now 7.3 and 7.6 | before 1.26, now 1.02 | fans 1.8 to 3.8 mm, target 4.2 | ran, seen in the engine | fixed, won two blind pairs | soil `ecefb74d3` | merge |
| | Talus, 14 to 29 cm | 30 to 119 m | 0 buried, 1 % floating | merged 0.75 to 0.81; boulders 0.71 to 0.74 | 23 % of full scree, measured sizes give 31 | ran, light an estimate | clean (height), open (light) | band-30-10cm `048981328` | picture at 15 to 240 m |
| | Scree too small to draw (boulders) | fades in 8 to 31 m, out 1.7 to 2.1 km | - | 0.86 to 0.88 of the ground beyond | contrast 1.5 times at 120 m, 5.4 at 500 m, 7.6 at 1 km | ran | fixed (its lane: light 0.98 to 1.03, contrast 0.31 to 0.09) | boulders-scree-next `f4a4f42c` | picture |
| | Deposit too small to draw (boulders-b2) | 40 to 320 m | 13 to 20 % of small stones have no solid | before 1.37; fixed under 1.02 (its lane's numbers) | noise of 11 % per pixel past 750 m (read) | ran | fixed (light), open (noise) | boulders-b2 `a303eab51` | picture; fade the tone |
| | Rock blocks of 25 cm (painted) | 57 to 114 m | - | as 4 m blocks | not checked alone | ran | fixed for lit faces | agree-rock `5e9d695f` | add the line above, picture |
| 10 to 3 cm | Steppe floor between plants | 4 to 16 m | straw: 0.10 seen as 0.035; fixed | before 1.34, under tufts 1.51; fixed 0.98 to 1.02 | contrast 0.09, truth 0.22; fixed 0.22 | ran | fixed, off by default | band-10-3cm `24ce42bfb` | picture with `FLOOR_MEAN 1`, then the grass colours tuned over the bright floor |
| | Forest floor (merged shader) | 4 to 16 m | not checked | before 1.47; fixed 0.98 to 1.00 | contrast 0.36 and 0.25 at 22 and 45 mm, truth 0.53 and 0.40 | ran | fixed (light, off by default), open (contrast) | band-10-3cm `24ce42bfb` | picture; time longer leaves |
| | Leaves of the new litter floor | 10 to 20 m | none | 0.98 to 1.05 | aspen 0.06, truth 0.56; with one number 0.56 | ran | open, fix sent | band-10-3cm `46ca83e04` | litter-union takes 2.1 and 1.5 |
| | Seedlings and saplings | levels of the mesh; gone 34 to 45 m | leaf area 1, 0.69, 0.44; fixed 1, 0.99, 0.99 (sapling not) | about 1.1 past 45 m under oak | nothing takes over past 45 m | ran, light an estimate | open, fix sent | band-10-3cm `46ca83e04` | conifer-near: widen, then a green mean |
| | Foot of grass tufts | 7 to 26 m | 22 to 75 % of small tufts have no foot | 1.03 to 1.07 from thatch, more from sun | thatch 0.32 for 0.44 to 0.63 | ran | open, fix sent | band-10-3cm `46ca83e04` | grass: one row per profile |
| | Tufts to far tufts to canopy | 22 to 75 m, 285 m | not checked | 1.22 to 1.37 at sun 45 (blades to canopy) | ground hidden 0.90 for 0.73 at 10 degrees down | ran | open; far species fixed | xc-grass, note of 00:34; grass `acae1a1fb` | grass: the new `fill` row |
| | Soil tile, relief smaller than its texel | to 56 m | none | 1.09 to 1.20; with one line 0.94 to 1.05 | on one line with its neighbours | ran, the line worked out | open, fix sent | band-10-3cm `46ca83e04` | soil: check it is not counted twice |
| | Talus, 3.6 to 14 cm | 7 to 59 m | 3.6 to 7 cm: 4 % buried, 24 % floating; 7 to 14 cm: 0 and 10. Fixed: 0 | merged 0.68 to 0.75; boulders 0.67 to 0.71 | 7 to 14 cm: 15 % of full scree, measured sizes give 20 | ran, light an estimate | fixed (height), open (light) | boulders-fix-height `0447122b` | in terrain train T10, picture |
| | Rock blocks of 6 cm (painted) | 14 to 28 m | - | 0.95 at 30 m, 0.93 at 115 m; fixed 0.99 to 1.03 at 300 m | not checked alone | ran | fixed for lit faces | agree-rock `5e9d695f` | add the line above, picture |
| 3 to 1 cm | Rock faces, noise on approach | within 8 m | - | 1.00 | slope 0.07 kneeling; fixed 0.12, measured 0.135 | ran, seen in the engine together with the grain | fixed, won its blind pair at 1 m, approved for the terrain train | band-10-1mm-rock `d73bc609c` | not tested: shimmer in motion, granite, nearer than 0.8 m |
| | Talus, 1.8 to 3.6 cm | 4 to 15 m | **16 % buried, 36 % floating**; fixed 0 and 1.4 | 1.00 | not checked | ran | fixed | boulders-fix-height `0447122b` | in terrain train T10, picture |
| | Pebbles in soil, 8 to 31 mm | 7 to 28 m (estimate) | fixed with the larger stones | in the soil row above | 1.7 times too many at 8 to 16 mm before; now within a fifth | ran | fixed | soil `ecefb74d3` | none |
| | Crumbs in soil, 8 to 31 mm | same | same rule as the stones had: likely, not measured | not checked | share right within a third (asked, not seen) | read | not checked | band-3-1cm `63315ff47` | run the twin on crumbs |
| | Stones in the steppe floor | 4 to 16 m | not checked | in the floor row above | 2.5 % on every soil, survey 9.6 % by volume | estimate | open | band-3-1cm `63315ff47` | share from the soil map |
| 1 cm to 1 mm | Rock grain | within 1.8 m | - | 1.00 to 1.03, granite 1.03 at 0.25 m | before: nothing; now +8, -9, -22 % by octave | ran, seen in the engine | fixed, won its blind pair at 1 m, approved for the terrain train | band-10-1mm-rock `d73bc609c` | not tested: shimmer in motion, granite, nearer than 0.8 m |
| | Shine of rock, grains to one lobe | 1.8 m | - | 0.91 to 1.08 | not checked on quartzite | ran | clean | band-10-1mm `b8d8db87c` | none |
| | Crumbs in soil, 1 to 8 mm | 1 to 7 m (estimate) | not checked | not checked | 1 to 2 mm: half of the survey's share | read | open, fix sent | band-3-1cm `63315ff47` | soil: new crumb shares |
| | Sand grains, pores and crust in soil | 0.5 to 1 m (estimate) | not checked | in the soil tile row | not checked | read | not checked | soil `ecefb74d3` | run the twin at 0.5 mm |
| | Grass blades | 54 m near grass | not checked | in the tuft rows | not checked | read | not checked | grass `c5081b4e2` | width against measured leaves |
| | Needles and twigs | not checked | twigs none | twig ground within 3.3 % in colour | not checked | ran in part | not checked | band-10-3cm `46ca83e04` | same test on needles |

## Where to look next

1. **Empty cells.** Light steps of relief in pages (every band over 1 m), crumbs, sand grains, blades and needles: nobody has looked.
2. **Steep ground outside the lidar needs two rules, not one.** On soil the noise is too strong, on rock far too weak, and more noise on rock looks like rubble. band-30-10 and band-10-3 now agree on this. Slope there comes from 30 m radar and is too low on cliffs (not measured by how much).
3. **One light target for loose rock.** Close stones stand at about 0.67 of smooth ground's light, scree at 0.87, ground beyond at 1. Correcting one alone widens the step to the next. Which end is right depends on the measured colour of a real fan, which is not known.
4. **Do not count twice:** the 100 to 30 m fill also fills 32 to 64 m, so no long noise cells on top of it on slopes; the soil light line and a roughness term in the resolve may be the same shade.
5. **Numbers can fool us.** Four fixes met their targets and were still wrong: two relief generators at 10 to 3 m looked like pimples and gravel, the fill at 2 to 4 m rested on one old survey, and darkening close rock alone turned its light step round. A second source or a picture comes before a merge.
