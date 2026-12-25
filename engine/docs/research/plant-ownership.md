# Who owns the large plant at a spot

Read at swarm tip e72d15709 (2026-12-25). "Near" is an instance, "map" the conifers' tree map (ADR 0090, about 5.6 km), "far" a per-pixel canopy. Checked by `layers/trees-conifer/stand/tests/placement.rs`.

| Who asks | Whom, and what | Near | Map / far | Same rule near and far? |
|---|---|---|---|---|
| conifers | `shrubs`: `ShrubCover::owns` through `taken` (map.rs `tree`) | yes | yes, the map holds the same trees | yes. Asked at the cell centre, not at the trunk (up to about 3 m away) |
| conifers | geology: rest class 1 switches `taken` off | yes | yes | yes |
| far stand | `shrubs`: `stand_keep = 1 - (a - 1)` (app.slang), a from `own = max(thicket, zone * shrub_owns)` | - | yes | no: CPU `owns` has no thicket term, takes the cover of one cell where the shader blends four, and cuts at 0.5 where the shader mixes |
| far stand | tree map: needle communities and rock leave their average cover to the map (`map0`, `map1`) | - | yes | no: other communities keep the average cover, the map adds only stragglers there |
| shrubs | conifers' groves | nobody asks | nobody asks (only `own` changes) | yes: bushes stand under the groves at both distances |
| shrubs | geology: `skip = rm.stand_on_rock` (shrubs.slang) | **not asked** (near.rs) | skipped | **no** |
| shrubs | lidar cover and community (`Site::of`) | this cell's value | blended between four cells | **no**: near has 38 m steps |
| broadleaf | `shrubs`: `leave(GAMBEL_OAK)` (pass.rs), everywhere, whether or not shrubs draws there | yes | same list | yes, but nobody checks that shrubs draws |
| broadleaf | wetland: no root in river or pool (ground is NaN) | yes | same list | yes |
| broadleaf | conifers, shrubs | nobody asks | nobody asks | - |
| lake willows | lake level, slope (shore.rs); no plant layer | yes | same list | yes |
| conifers, shrubs | river, marsh | not on the tip; swarm/wetland adds `in_water` for all | same | yes, once merged |
| every plant | loose blocks (talus.rs) | nobody asks | nobody asks | - |
| sagebrush | `SAGE_ON = false`: shrubs draws none, the materials' steppe does | off | off | yes. swarm/sage turns single plants on and must set `sage_near` |
| aspen, maple, birch | `STW_ASPEN=1`; off, none are planted | off | off | yes |
| deadwood | not merged (swarm/deadwood) | - | - | - |
