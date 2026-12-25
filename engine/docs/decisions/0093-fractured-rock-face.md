# ADR 0093. Rock as a hierarchy of blocks

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** geology, materials, app resolve, trees-conifer (through `rock_unmix`)

## Context

The first quartzite material (ADR 0018, 0025, 0027) added independent terms: lichen noise, streaks, joint lines, bed steps. Nothing lined up, the lines were not where the light broke, and from 100 m to 3 km the rock read as brushed cloth. Its edge was a contour line, so rock met plants like cut paper, and the rest colour of a 38 m cell showed as green paint on walls.

## Decision

1. **One structure owns everything.** Rock is six nested levels of blocks (32, 16, 4, 1, 0.25, 0.06 m), each a jittered cell volume in the block frame. A block's hash gives its mineral tone, stain, tilt, the joint plane it broke along and its height out of the face. The boundary between two blocks gives the open joint, the riser this view shows and the shadow the step casts at the current sun (closed form, no ray march). Code: `layers/geology/shaders/rockface.slang`.
   The block frame is the measured bedding: along strike, down the dip, across the beds. The beds dip 40 to 65 degrees toward azimuth 334 to 351 around the summit (Crittenden 1965, in Utah Geological Survey map M-285DM); 1 m lidar gives one dominant plane, 52.7 toward 340.1 (lane scout-fracture). So the face's great slabs are bedding planes and its clefts run down the dip. The two largest levels are 16 times longer down the dip and open only along the fall line. The earlier provisional value (30 toward 18) put cracks across the slabs. Trees' niches keep the lidar joint azimuths.
   A 128 m noise keeps most of the face as quiet slab; the 4 and 1 m joints of a slab return as they resolve close up.
2. **All lithologies** get it, with their own reflectances and block shapes (quartzite, granite, argillite, limestone). Quartzite, varnish and crust lichen use the measured values of `docs/research/measured-optics.md` (lane optics). Before, only quartzite had a material.
3. **Edges follow blocks.** A block is bare or buried as a whole, soil fills joints, and loose stones thin out below (`outcrop_cover`). Cells without a mask use the same rule with the cell fraction as the margin.
4. **Walls are bedrock.** Where the drawn surface is steeper than about 45 degrees the cover is rock, whatever the 2.4 m mask says.
5. `geology.rock_normal.w` is now the share of direct sun past the block steps (it was a constant 1). Consumers multiply the direct sun by it.
6. `rock_unmix` no longer pins a class 1 cell's rock to the 30 m albedo (it could run to 4x where terrain's shade and `terrain.normal` disagree); the rock keeps its end member within 0.8 to 1.25.

## Alternatives considered

| Option | Limitation |
|---|---|
| Tune the independent terms (ADR 0084) | Edges, colour and light stay unrelated; tried in December, chip outlines stayed visible |
| Displaced geometry for every block | The right next step under about 30 m; terrain's height pages are terrain-a's lane |

## Consequences

`STW_QZ_WEATHERED=0` keeps the first material and `=1` the ADR 0084 study for A/B. The reflectance mean is set by the palette, not measured against the 30 m albedo, so rule 4 against satellites is looser on rock (owner direction 2026-12-19: photorealism first). One bed attitude stands for every lithology and the whole range, which is only measured around Mount Olympus. Trees placed by `qz_niche` still use the first material's cracks, not these joints.

## How we would know we were wrong

Rock mean changes with distance by more than 5%, blocks shimmer or slide in motion, or the material pass exceeds its budget line.
