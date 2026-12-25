# ADR 0166: Conifers stand in groups placed by a parent and offspring process

**Status:** Proposed (code off by default: not ready, see "State on 2026-12-25")
**Date:** 2026-12-25
**Affects:** trees-conifer (tree map of ADR 0090: placement and size only), one line in apps/stw

## Context

Real conifers here stand in groups that share a base, with young trees at the rim and open ground
between. The tree map of ADR 0090 decides each 4.5 m cell alone, so its trees are spread evenly and
nearly equal. Measured on five 1 km tiles of the 2013 lidar at Mount Olympus (canopy over 3 m):

- Canopy in 9 m squares spreads by 0.24 to 0.31 around its mean; a drawing of the old rule by 0.15.
- 0.35 to 0.69 of the tree tops stand in connected canopy of more than ten tops; old rule 0.02 to 0.05.
- With the cover of a 36 m block known, landform explains only 1.6% of where trees stand inside it
  (scout-succession). Clumping is a process of its own, not a map of hollows.
- A crown seen by the lidar is 1.9 m in radius at 5 m tall, 2.8 m at 11 m, 4.0 m at 22 m.

## Decision

1. **Parents.** A planet-fixed block of 8 x 8 map cells (about 36 m) adds up the crown area that the
   measured cover of its cells asks for: lidar cover where measured, else the June cover as before.
2. **Groups.** Sixteen hashed sites per block stand in line by ground suitability and hash. Each group
   takes a height (closed cover is taller, patches of about 100 m are alike) and 1 to 16 members.
3. **Members** are the map cells around one lattice corner: the tallest in the middle, the others
   pulled towards the corner in proportion to crown size, younger ones at the rim, broad crowns with
   skirts to the ground outside. One kind leads each group.
4. **The budget closes the block.** Groups are placed until the crown area is spent, the last tree by
   hash. Tighter groups therefore leave wider gaps, and cover per hectare is the data's (rule 4).
5. **Lidar steers where it resolves groups.** `tree_field/v1/front.bin` holds canopy share and top height
   per map cell (1 MB, `layers/trees-conifer/tools/tree_field.py`). It ranks the sites, sets the leader's
   height and keeps measured openings open. On rock a block never gets less than the rock field's cover
   (38 m cells); what the seen canopy does not use goes to trees of at most 7 m in cracks, an assumption:
   the lidar misses small trees on steep rock, by how much is not measured. Elsewhere the same process runs without it. Source: USGS
   3DEP Wasatch 2013 (1 m canopy heights of data-pipeline-0012, six 1 km tiles). SHA-256 of the file built
   2026-12-24: 45898a22305387ed343d0c30ad213b7dff727136a0872bd1feba9556d07662d9.
6. Until the tests pass it is a switch: `STW_GROUPS=1`, or `=2` without the lidar file. Unset is the map of ADR 0090.
7. The map, its format and both renderers stay as they are, so every distance shows the same trees.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Noise and landform bands per cell (ADR 0090) | Bands, but even spacing and equal trees inside them |
| Cohort patches with split counts (scout-succession) | Gives neighbours alike heights and exact counts; does not make trees share a base or leave gaps |
| More than one tree per map cell | Needed for stems closer than about 2 m; twice the walk's tests. Later, if near views ask for it |

## Consequences

- A block reads its own cells and a rim of two, so any two windows agree (test passes).
- Yes or no choices compare hashes with integer sums. The inputs (cover, suitability, crown area through
  `powf` and `exp2`) come from CPU
  floats, quantised to integers, as in ADR 0090: not proven bit-equal on other machines. The map is made
  on the CPU only, so near and far cannot disagree.
- `STW_DATA` needs the new file for the measured groups; without it the engine says so and goes on.

## How we would know we were wrong

A blind comparison at vv014 prefers the old trees; crown area per hectare departs from the cover asked
for by more than 12%; or the stand pass costs more than 1.5 times as much.

## State on 2026-12-25

Known: blind reviews preferred groups at vv014 three times (small margins) and the old map from the air
three times (twice clearly). The cover test fails: asked 0.05, got 0.019, outside the 12% above. The test
that measured openings stay open fails too. So by this ADR's own measure decision 4 is not met yet.
Not known: cost of the stand pass, cover at 0.15 and more, the seam beyond the map's edge, and whether the
old map is word for word the same with the switch off (only tree counts were compared, before the merge
with the swarm branch).
