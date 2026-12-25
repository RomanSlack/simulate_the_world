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
