# Hand-over audit: do both sides of every switch show the same world?

2026-12-24, lane `audit-continuity`. Rule: [landscape-continuity](../goals/landscape-continuity.md).

**Ran** means computed on the CPU from the constants and formulas in the source at a git ref:
`engine/tools/handover-audit.py [--only=...] [REF ...]`, the tests named `handover` in
`stw-trees-conifer-stand` and `stw-shrubs`. **Read** means taken from the code without a calculation. No image was
rendered for this audit, so the order by visible effect is a judgement from the numbers.
"Base" is `swarm/2026-12-25` before 21:45. Lanes were read between 20:30 and 21:55.

## Gaps, ranked by expected visible effect

| # | Hand-over | Distance | What disagrees | Size | Evidence | State |
|---|---|---|---|---|---|---|
| 1 | Tree shadows on the ground | 215 to 255 m | shadow: broadleaves have none past the sun map, but are drawn to 2.5 km | ground between trees 1.2x to 2.2x brighter at sun 20 deg (tree cover 0.1 to 0.5), 1.1x to 1.8x at 60 deg | ran | proposed to plant-shadows, light, valley-trees, conifer-b |
| 2 | Rock block levels to their mean (terrain-b) | footprint 20 m to 5 mm | colour: an unresolved level counts 0.93, a drawn one averages 0.99 | tone 0.92 far, 1.34 near | ran | fix sent to terrain-b: 0.99 and 0.945 keep it within 2% |
| 3 | Riparian groves to the stand | 2.3 to 3 km | presence: valley creeks 0.13 near, 0.00 far; montane creeks 0.09 near, 0.90 far | groves vanish or thicken | ran | proposed to valley-trees, conifer-b |
| 4 | Rain and thaw on plants | grass 22 to 54 m, trees about 2.5 km, conifers 300 to 420 m | wetness: far forms darkened like bare soil, near ones stayed dry | light kept 0.56 to 0.68 far, 0.80 to 1.00 near | ran | fixed: fcd648aa, 71f60af3, 9bf55e7d |
| 5 | Placed broadleaves to the stand | 2.57 to 3.43 km | presence: the placed disc ended before or after the stand's fade | at 2900 m 16% of directions had no trees, 34% had them twice | ran | tried and reverted: moving both to 2350 to 2550 m removed the valley groves, because the stand has no riparian trees (gap 3). Fix gap 3 first |
| 6 | Grass blades to canopy | 22 to 54 m | presence: the canopy covers more ground than the blades | seen at 30 deg: 0.54 to 0.84 (base), 0.58 to 0.93 (grass lane), drained flats | ran | proposed to grass, with a fill per profile |
| 7 | Steppe shrubs | 15 to 340 m | presence and place: up to three sagebrush populations on different lattices | grass's own shrub cover 0.32 at 15 m, 0.03 at 54 m, 0.15 at 216 m (base) | ran | lanes agreed: sage to 340 m, valley-floor beyond; the grass canopy's part is proposed |
| 8 | Snow on plants in a thaw | all | snow: shrubs and grass lose all of it, trees keep 0.41, the stand 0.33 | trees and stand agree within 0.08 | ran | noted to shrubs |
| 9 | Lake mirror to open sky | 1.5 to 3 km | reflection: the mirrored terrain fades out | not measured | read | water-snow moves it to 6 to 9 km |
| 10 | Sun by height | all | light: the height factor reaches terrain, not blades, trees, shrubs or stand | not measured | read | open, belongs to light |

## All hand-overs

"Same" means both sides use the same address, map or formula.

| Representation | Distance | How it blends | Presence | Height | Colour | Shadow | Wetness |
|---|---|---|---|---|---|---|---|
| Terrain levels | continuous | geometry morph | same | same | same | horizon pages, not checked | same |
| Rock blocks (terrain-b) | footprint S/4 to S/2 per level | smooth weight | same lattice | same | gap 2 | mean step shadow 0.87 far, 0.88 to 0.90 near (sun 45 deg); 0.49 and 0.60 at 12 deg | same |
| Outcrop and wall cover (terrain-b) | footprint to 38 m | smooth weight | wall kept at all distances since 1cf55004 | same | same | same | not checked |
| Coarse talus | 55 to 150 m | fade | boulders lane rewrites it | not checked | not checked | not checked | not checked |
| Grass blades to canopy | 22 to 54 m | alpha | gap 6 | canopy has none | pigment 0.72 to 0.99 of the blades at 30 deg (base) | canopy sun 0.92, blades 0.70 to 0.89 at 30 deg | fixed |
| Shrubs near to far crowns | 110 to 160 m (oak), 60 to 90 m (sagebrush); sage lane 240 to 300 m | per plant | same lattice | same | not checked | not checked | fixed |
| Conifers near to traced spires | 300 to 420 m (conifer-a, conifer-b); 800 to 1000 m in the base | per-tree hash | same map | same | not checked | conifer-b: mapped shadow from 180 to 250 m | fixed |
| Traced spires to stand | about 5 km | map edge fade | not checked | not checked | not checked | not checked | fixed |
| Broadleaves to stand | trees end 2570 to 3429 m, stand 2800 to 3000 m | disc edge against a fade | gaps 3 and 5 open | not checked | not checked | gap 1 | fixed |
| Aspen stems (aspen) | 240 to 700 m | thinning against the stand | same clone lattice | not checked | not checked | not checked | not checked |
| Lakes | 1.5 to 3 km mirror; waves to 17 km | fade | same | same | gap 9 | not checked | does not apply |
| Rivers | footprint over width | fade | same | same | not checked | not checked | does not apply |
| Snow relief and drifts | 5 to 40 m | fade | same depth field | normals only | same | contact shadow ends at 10 to 18 m | does not apply |

## Also checked

- The community fields (base, `valley`, `wasatch`) name the same leading community in every
  cell compared, at levels 14 to 20 (ran).
- Mean lidar shrub cover differs from ecology's table: montane sagebrush 0.019 against 0.09,
  patchy oak 0.36 against 0.49, maple ravines 0.50 against 0.44 (ran). Not a hand-over, but
  any layer that mixes the two sources will show it.

## Not covered

Lanes that had pushed little or nothing: soil, cliffs, canyon, moss, plant-shadows, wetland.
The canopy to terrain colour fade at 6.5 to 8.5 km. The rock twin leaves out colour mix,
grain and facet normals, and uses Gaussian stand-ins for two noises.
