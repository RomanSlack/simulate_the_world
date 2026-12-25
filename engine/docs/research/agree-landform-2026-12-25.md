# Agreement of the terrain surface between its forms (2026-12-25, agree-landform)

Pages v4 only (`rock1` of terrain-a was not on the pod). Code: swarm tip 40c8a450. Everything here is
computed on the CPU by `layers/terrain/tests/landform_agree.rs`; no picture was judged.

## Forms

| Form | Where | Drawn at | Fades by |
|---|---|---|---|
| Height pages L6 to L23, area means of the 1 m survey | `terrain/src/pages.rs` | source of all below | - |
| Drawn mesh, vertex level V, cells of about 4 px (up to 16 px on gentle ground seen flat, `incidence_factor`) | `terrain/shaders/terrain.slang` cs_generate, vs_main; `select.rs` | everywhere | morph to V - 1 between 0.60 and 0.85 of the split distance |
| Noise octaves under the data cell (V > page level) | cs_generate, `height.rs` | cells under 1.2 m on lidar | one octave per level, same morph |
| Normal tile at V + 1, V + 2 | `terrain.slang` shading_normal | pixel under half a mesh cell | pixel footprint |
| CPU readers at fixed levels 18 to 32 | `Terrain::height_at` callers | plants, stones, water, camera | none: one level at every distance |
| Horizon shadows | `lighting-gi/src/horizon.rs` surface_height | page level of the clipmap | lane agree-shadows |

Readers nearer than 150 m belong to test-ground (its tests, its note), rock and stones to agree-rock and agree-talus.

## Page levels

Difference from level 23 over squares of 1.2 to 1.8 km. Light is Lambert with the level's own normals and white
ground, mean of eight sun azimuths, seen from above, as a ratio to level 23. Cast shadows are not in it.

| Level, cell | Olympus: mean, crest (p99.9) | light, sun 20 / 45 / 65 deg | rms slope | Twin Peaks: mean, crest | light, sun 45 deg | Foothill light, sun 45 |
|---|---|---|---|---|---|---|
| 23, 1.2 m | 0, 0 | 1 / 1 / 1 | 1.35 | 0, 0 | 1 | 1 |
| 21, 4.8 m | 0.00, -0.10 m | 1.002 / 1.000 / 1.004 | 1.18 | 0.00, -0.07 m | 1.000 | 1.003 |
| 20, 9.5 m | 0.00, -0.54 m | 1.003 / 1.005 / 1.014 | 1.09 | 0.00, -0.04 m | 1.003 | 1.005 |
| 19, 19 m | -0.01, -1.40 m | 1.003 / 1.016 / 1.031 | 1.00 | -0.01, -0.68 m | 1.009 | 1.007 |
| 18, 38 m | -0.03, -4.67 m | 1.001 / 1.037 / 1.059 | 0.90 | -0.04, -2.74 m | 1.020 | 1.009 |
| 17, 76 m | -0.13, -11.2 m | 0.995 / 1.070 / 1.098 | 0.80 | -0.19, -10.2 m | 1.038 | 1.010 |
| 16, 153 m | -0.43, -30.6 m | 0.984 / 1.117 / 1.149 | 0.70 | -0.78, -28.1 m | 1.065 | 1.010 |

- **Mean height agrees**: 0.03 m or less down to 38 m cells. The -1.8 m and more from level 15 up is partly the
  square's edge (cells reach over it), so it is not a fault by itself.
- **Slope lost in coarse levels does not come back as normal spread.** Light seen from above grows by
  at most 1.7 % per level down to level 19 (3.1 % in all, sun 65) and at most 4.7 % per level down to level 15. The one step over 5 % is
  Twin Peaks from level 15 to 14 (6.8 %, sun 45): 305 to 611 m cells, seen only from orbit, and there the square's edge counts too.
  A pixel is 19 m wide at 18 km for the owner's 60 degree view, so nearer than that this is not a visible step.
- Seen from 15 degrees up with the sun in front, the ratio reaches 1.07 at 9.5 m and 1.15 at 19 m cells on Olympus.
  That number leaves out cast shadows and ground hidden behind ground, so it is an upper guess, not a finding.
- **Borders:** not measured again. audit-terrain checked v4: 0.02 m or less from level 17 up (its note, 22:15).

## Skyline: drawn mesh against the finest surface

Steady state, real selection and morph, 300 azimuths across the picture, rays to 40 km. Finest = level 24 height function
(1 m pages plus one octave). Negative: the drawn ridge stands lower. Pixels of each photo's own size and lens.

| Pose | px per rad | ridge, median distance | mean | worst 5 % | median | median in metres |
|---|---|---|---|---|---|---|
| vv001 | 10,325 | 15.4 km | -0.71 px | -1.93 px | -0.55 px | -0.85 m |
| vv009 | 3,361 | 16.8 km | -0.78 px | -1.81 px | -0.69 px | -3.8 m |
| vv014 | 4,514 | 3.4 km | -1.13 px | -2.79 px | -0.89 px | -0.73 m |
| owner, 60 deg | 935 | 21.3 km | -1.07 px | -2.17 px | -1.04 px | -18 m |
| valley-trees | 4,102 | 31.5 km | -0.49 px | -1.36 px | -0.40 px | -3.1 m |

- **Every skyline is drawn 0.5 to 1.1 px too low**, always the same way. The offset stays near one pixel at any distance, so by
  itself it is no jump; it blunts sharp crests. Ground under a fixed-level reader (trees, stones) on a crest is lowered as well.
- Likely cause, reasoned and not separated by a run: page cells are area means (a crest loses about c^2/24 of its curvature) and
  flat triangles hang below a crest (another c^2/12 on average), with c the 4 px cell.
- **Not measured:** olympus-air, and the table of reader height against drawn mesh from 150 m to 40 km. The run ended at its time
  limit, a second one got no build slot, and builds closed at 01:15. So whether far plants float or sink is still open.

## CPU against GPU heights

`terrain-metrics normal`, RTX 4090 (pod 6), generation kernel read back against f64, one cluster (81 vertices) per level 20 to 32
at the Twin Peaks summit. Largest height error 0.031 mm at level 20 and 0.014 mm or less from 21 up; morph target 0.47 mm at level
20, 0.12 mm or less from 22 up; normals 0.058 degrees. Contract: 1 mm + 1e-6 of the height. **Agrees**, at this one place.

## Cube-face edge

`terrain-metrics seam`, CPU, 600 points of the face 4 / face 2 edge, 125 W to 95 W. At level 11 the step is 0.06 m at most. At levels 20 and
32, 60 points step by more than 1 m, 9 by more than 5 m, the largest **20.3 m** at 110.925 W. All 60 have page level 12 on one side and 11 on
the other: the finer pages stop at the face edge. That is data coverage about 255 km north of home, not the mapping. Skirts hide the gap, not the step.

## Proposal for the low skyline (untested)

At a cell corner Catmull-Rom weighs the four cells per axis -1/16, 9/16, 9/16, -1/16. The same four samples weighed -1/12, 7/12, 7/12, -1/12
give the point value of area means; -1/8, 5/8, 5/8, -1/8 would also lift the triangles to the ground's mean. No extra page reads.
- Only where vertex level = page level and a finer page exists, for the vertex and for its morph target. The finest pages must keep Catmull-Rom,
  since every near reader stands on it. "A finer page exists" must come from the page store, not from residency, or the ground depends on loading.
- Node bounds must grow with it: CR_OVERSHOOT 0.28125 becomes 0.389 for 1/12 and 0.625 for 1/8, in select.rs and select.slang.
- Readers at levels 18 to 22 (`height_at`) keep the old weights unless they are moved too.
- Test first: `git show 193c11d6b:engine/layers/terrain/tests/landform_agree.rs` compares the three weights on the skyline and on the
  reader gaps. It has never been compiled.
