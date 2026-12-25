# ADR 0177: Bare rock is drawn as the closed solids between its joints

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `terrain-micro` (owner), `terrain` (its colour, normal and depth targets), `geology` (rock margin on the CPU, rock material), `apps/stw`

## Context

Rock within about 500 m is one soft skin: terrain is a height field sampled at 1 m, so it has no sharp ledge, broken corner, open crack or rock silhouette (critic-notes 2, critic2-notes 1). A shader can draw joints on it (ADR 0093), but the outline, the contact and the cast shadow stay those of the skin.

## Decision

1. **Cells.** The beds (52.7 degrees toward 340.1) and two joint sets split space into cells of about 12 m, those into cells of about 3 m, and broken ones into about 0.8 m. Every plane is a hash of its integer number inside its parent, so neighbours share it. A joint's gap (1 cm to 0.6 m) is given up half by each side.
2. **Ground.** A 3 m cell is cut by an outer face near the terrain under it, lifted 0.75 m on average plus a hashed amount per 25 m mass, root and cell. Where a joint plane lies within 37 degrees of the slope, six cells in ten break along that plane: a tread and a riser. One in ten has fallen out and leaves a notch. Over a crest up to four more cuts follow the ground down the far side. No corner stands more than 3.2 m over the ground, and a block's middle stays near or under it, so nothing hangs or sticks out as a plank.
3. **Where.** The rock field's 2.4 m masks (`RockField::margin_at`, the shader's `mask_margin`). Where they end, the lift falls to 1.4 m under the ground, so an outcrop's edge sinks into the soil block by block. The same rule leaves about half of the rock smooth (1,921 of 3,600 points in the test tile), in bands along the beds, and keeps gullies open, so walls, broken ledges and drainage lines stay apart. Lithologies that the material has no colour for (unconsolidated, shale, volcanic, metamorphic) get no blocks.
4. **Solids.** The plane cutter of ADR 0112 (`block_shape::Solid`) makes exact convex polygons: joints, outer faces, broken corners, and near the eye a blunt edge on every edge in the open. All are closed.
5. **Drawing.** Tiles of 19, 38 and 153 m, one per detail, made on worker threads and packed into pages of a few dozen blocks (12 bytes a vertex). A compute pass culls pages against the view and the sun map and writes the draws. The 0.8 m blocks go when they are 3.5 px; between 85% and 100% of the distance where a 3 m block is 3.2 px, everything sinks into the terrain, which carries the same rock from there. The pool holds 4,096 pages (133 MB, made at start). If a view needs more, all three distances shrink until it fits.
6. **Material.** Alpha 2/3 in `terrain.normal` marks a stone. `terrain.color` alpha is 128 + 8 x sky seen between the blocks + tone (the split ADR 0127 uses). `geology.rock` gives these pixels the skin's own colours and leaves out its drawn joints of 4 m and more.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| ADR 0127 (lane `cliffs`): boxes of the 64/20/6/1.6 m joint network, grid vertices slid onto planes on the GPU | Same idea for walls over 45 to 55 degrees. Its long boxes stick out of the slope as planks; here a block cannot leave the ground by more than its lift, sizes stay within about 3 to 1, and gentle bare rock is covered too. If both are kept, one of them must own a slope |
| Instancing the 80 talus archetypes | Neighbours would not share planes: a pile, not bedrock |
| Relief march in the pixel (lane `terrain-b-b2`) | No outline, no shadow on plants |

## Consequences

- True edges, cracks, contacts and shadows; the terrain stays below as a floor.
- Plants, trees and loose rock still stand on the terrain, up to about 1.5 m inside a block.
- Shadows of blocks reach as far as the loose rock's sun map.
- Collision uses the terrain.

## How we would know we were wrong

- A blind reviewer prefers the skin at 30 to 150 m, or sees a loss at 1 km.
- Blocks pop or slide where the detail changes.
- The passes cost more than their slice on the reference machine.

## State on 2026-12-25 (not ready to be accepted)

- **Known defect: 0.8 m cells overlap.** `cells_fill_space_once` fails: 553 of 4,000 points lie in no cell or in two. A cell keeps only its own six planes, and since joints are skewed, an inner joint can run past the far side of the parent into the neighbour. A numeric model of `Cell::split` gives 13.6% wrong (the test 13.8%), and 0 of 24,000 points once a cell also keeps its parent's planes. The same model shows that `lo`/`hi`, treated as an upright box, put a 3 m cell's centre 0.7 m off (median; p90 1.7 m), which decides where it is seated. Fix, not yet written: cut each solid by its parent's planes too, and take the centre from the three pairs of planes.
- `cover_equals_the_mask` fails: 499 of 658 rock points outside the quiet bands covered (0.76, wanted 0.80). Cause not shown. The misplaced centres and the stricter seating rule are the suspects.
- `solids_are_closed`, `tiles_agree_across_borders` and `deterministic_and_packed` pass.
- Blind verdicts against the skin, final build: 120 m view for the blocks (fair), olympus-air for the blocks (narrow), vv014 with the photo for the blocks (clear; but the long steep clefts of the big wall are nearly gone and its chips are all of one size), the 40 m slab for the skin (modest: plates look like thin boards laid on the wall). The build before the quiet bands won all four views (slab modest, 120 m, air moderate, vv014 clear).
- Group time p50 0.08 to 0.14 ms, 1.4 to 2.3 M triangles listed before culling (RTX PRO 4500, shared, indicative). Not measured on the reference machine.
