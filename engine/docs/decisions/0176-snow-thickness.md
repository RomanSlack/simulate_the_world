# ADR 0176: Snow is a thickness in metres, and its cover follows from it

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** snow-ice (`src/depth.rs`, `snow.slang`), and through `snow_ice.surface` and `snow_ice.ground` terrain, grass, conifers

## Context

Snow was a colour laid over the ground by a noise threshold on the measured covered share F of a 1 km cell. It lay on walls like icing, its bare patches were blobs of tens to hundreds of metres, and nothing stood out of it. The lay field (snow-ice-0013) ranks ground by shelter, hollows and sun and still covers exactly the share F, so 4 cm of new snow with F 0.37 on the valley floor became mud with puddles of snow (blind verdict water-snow-981793647).

F was fitted to MODIS, which counts grass and brush standing out of the snow as "not snow". The engine draws those plants near the eye. Taking them out of the ground cover as well counts them twice.

## Decision

- Bake a thickness d (m) on the three nested grids of the lay field, from the measured depth of the cell: wind moves it within 1 km with mass kept, slopes shed what is over their holding depth to the lower neighbours (Gruber 2007), sun and air melt it in spring.
- Cover is a result. Ground roughness r has P(r < d) = tanh(d / z), with z 1.5 cm on open ground and 30 cm (ledge depth) on walls. A pixel is snow where d is over r. Texels hold area means of d and of cover, so every distance shows the same share.
- What the fitted F has beyond the ground's own roughness is plants: they show as patches under 8 m from the distance where drawn grass ends.
- The snow edge is thin: opacity follows the local thickness.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Rank ground and cover the share F (snow-ice-0013) | A share has no thickness: no thin edges, no fans, and F counts plants |
| Displace the terrain mesh by d | Touches terrain, grass, trees and shadows. Next step near the eye, where d is over 0.3 m |
| Snow particles or a solver at run time | Not needed for a settled pack; costs the frame |

## Consequences

One texture (38 MB) and one bake of a few seconds on a worker per 1/40 degree. Snow in a cell keeps its measured volume, no longer its measured F near the eye: ground cover there is higher, and the drawn plants must supply the rest. Plants that are not drawn leave the near ground too white.

## How we would know we were wrong

Mean snow cover in a view from 1 km up departs from F by more than 0.05; or walls in photos of the same week carry more than the 5 to 30% this gives; or the blind critic prefers the lay field on both a peak and the valley floor.

## State on 2026-12-25

Known: blind critic, plain and peak, better than the old cover (clearly) and on the plain than snow-ice-0013 (clearly); on the peak better than snow-ice-0013 with the wall that is in the code (modestly), worse with level ledge stripes (reverted). Not known: cost alone on a quiet GPU, the view from 1 km up against F, motion, anchor jumps in flight. June patches (`STW_SNOW_SUMMER=1`) tie on vv014 and stay off.
