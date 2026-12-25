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

## Measured (CPU, 9 x 9 level 18 cells per place, tip 521029e00)

| Place | Conifers, shrubs | Conifer trunk with a shrub stem in it | Plants in loose blocks (conifer, shrub) | Woody lidar cells: all, bare near, bare far |
|---|---|---|---|---|
| Mill Creek draw | 1195, 22144 | 36 | 6, 60 | 73, 0, 13 |
| Olympus foot, trees-on-rock border | 311, 12896 | 3 | 2, 33 | 40, 0, 8 |
| Olympus foot, clearing of vv014 | 779, 21252 | 9 | 0, 24 | 80, 0, 0 |
| Lake Blanche (no lidar cover) | 918, 1529, and 364 willows | 1 | 1, 0 | - |

- "Bare" is a cell with at least 30% woody cover in the lidar where all layers together draw less than a third of it. The bare far cells are bushes on rest class 1 (`shrubs.slang` skips them, `near.rs` plants them).
- The vv014 clearing is no hole in the placement: brush stands in it. From afar the stand's average cover hides it.
- In the lidar box (261,408 cells) 1,182 foothill cells off rock have over 30% tall trees in a community that is neither needle forest nor thicket, and under 30% brush: the shrubs step back there and the map plants stragglers only. None of the real places above has such a hole; the made-up landscape does.
- No oak that trees-broadleaf leaves to the shrubs stands on ground where the shrubs draw nothing (659 oaks at three real places). "Draw" here is the near rule.
- Not covered: sagebrush and aspen (off), deadwood (not merged), the far shaders themselves (their rules are read, not run).
