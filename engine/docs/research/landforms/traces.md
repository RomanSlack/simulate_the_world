# Traces of animals and water

Code: `layers/terrain/src/landforms/traces.rs` (trails, harvester ant discs). Look and numbers on real ground: `layers/terrain/tools/traces_look.{rs,py}`. Hash stream 53 x 256.

## What existed (2026-12-25, 00:25)

| Trace | Where | State |
|---|---|---|
| Trail | `terrain-micro/shaders/include/soil_gen.slang` on `swarm/soil` and `swarm/ground-cover-b2` | A noise contour, about one per 60 m, patchy. It does not look at the ground, so it leads nowhere and runs up the fall as often as along it. Not merged. |
| Gopher mounds, squirrel holes, prints | same file | Real structure: one per 8 m cell at most, 30 % of cells (47 per ha), 32 to 56 cm across, 5 cm high; one in three has an open hole. Not merged. |
| Rills | `terrain/shaders/slope_cover.slang` on `swarm/slopes` | Tone along the fall, 16 m, no relief. |
| Drift line | `wetland/shaders/wetland.slang` | Lake strand lines and straw at the wetland margin. Merged. None along streams. |
| Ant discs | nowhere | |
| Terracettes | `landforms/creep.rs` (form-creep) | Theirs. Trails here never fill a slope: about one every 200 m or more. |

So this file builds trails that lead somewhere and ant discs, and leaves mounds to soil.

## Published numbers

How it was read: **page** = I read the text or abstract; **snippet** = only a search result quoting it; **estimate** = mine.

| Quantity | Number | Source | Read |
|---|---|---|---|
| Deer trail width | mean 51 cm, single trails 17 to 83 cm (Michigan dunes) | Damsteegt and Liu posters, Calvin FYRES 2014 | snippet (pages gone) |
| Game trail width, savanna | 20 to 60 cm | search summary, source not identified | snippet |
| Elephant trails, open savanna | width 44 cm (20 to 95), 312 m/ha, of which 203 m/ha bare | [Nomoto and Akomo-Okoue 2025](https://www.frontiersin.org/journals/conservation-science/articles/10.3389/fcosc.2025.1525065/full) | page |
| Ungulate trails, Dutch marsh | 10.5 % of the ground where red deer walk | [Wang et al. 2025](https://www.frontiersin.org/journals/remote-sensing/articles/10.3389/frsen.2025.1599128/full) | page |
| Trail angle against slope and body weight | exists: Reichman and Aitchison 1981, [doi 10.1086/283725](https://www.journals.uchicago.edu/doi/10.1086/283725) | title only, page refused | not read |
| Elk or deer trail length per ha, Wasatch | none found | | estimate used |
| Trail depth 3 to 4 cm, cut-and-fill bench on slopes | none found | | estimate |
| Harvester ant nests, *P. occidentalis* | peak 37 per ha, 1.87 % of the ground, nearest neighbour 10.6 to 13.6 m, evenly spaced (Arizona) | [Environ. Entomol. 54:764, 2025](https://experts.nau.edu/en/publications/colony-densities-and-spatial-patterns-of-harvester-ants-pogonomyr-2/) | snippet of the abstract |
| *P. owyheei* | 1.6 +- 0.16 per 0.04 ha (40 per ha), cleared 4.8 m2 per nest (Oregon) | [Soule and Knapp 1996](https://scholarsarchive.byu.edu/gbn/vol56/iss2/8) | page (abstract) |
| Colorado clearings | 4 to 20 per acre (10 to 49 per ha), 6 to 30 ft across | J. Range Manage. survey | snippet |
| Ant mound | 30 cm by 5 cm to 135 by 25 cm, mean 61 by 14 cm | review quoted in search | snippet |
| Gopher mound | 20 to 50 cm across, 5 to 25 cm high | Reichman 2007 in [Case 2012](https://andrewsforest.oregonstate.edu/pubs/pdf/pub4746.pdf) | page |
| Gopher mounds and casts together | up to 25 to 30 % of the ground a year | Huntly and Reichman 1994 in Case 2012 | page |
| Gopher winter casts | 5 to 10 cm wide, long; about 10 % of a montane meadow; a third to a half of all gopher soil; clustered under 1 m | Case 2012 (*T. mazama*, Oregon) | page |
| Gophers per ha, subalpine meadow | 28 to 67; about 1 mm of soil a year over the meadow | [Winchell et al. 2016](https://czo-archive.criticalzone.org/boulder/publications/pub/winchell-and-anderson-2017-gophers-as-geomorphic-agents-in-the-colorado-fro/) | page |
| Gophers per ha, Wasatch | 62 in meadow, 2 in spruce | Andersen and MacMahon 1981 | snippet |
| Squirrel burrows | 69 to 119 openings per ha (*U. parryii*, Yukon) | Yukon survey | snippet |
| Rill spacing | grows with the square root of diffusivity over erodibility; no field value found | Univ. of Arizona abstract | snippet |
| Drift line width and thickness | none found | | open |

Gopher mounds check out in size but not in number: 47 per ha of 0.15 m2 is 0.07 % of the ground, against 10 to 30 % for all gopher soil in a mountain meadow. In meadows soil needs clusters and winter casts. In dry foothills 47 per ha may be right.

## Trails: how

1. One node per level-15 cell (256 to 304 m): the best saddle among 16 places (up on one line through it, down on another, by 1 m or more over 64 m), else the hollow nearest to 20 m below the strongest saddle next door. Whole centimetres only, so the choice is the same everywhere.
2. Trails join neighbouring nodes. Saddle to hollow always, saddle to saddle 60 %, hollow to hollow 45 % (30 % on diagonals), by hash. A trail fades out as its mean grade goes from 14 to 30 %.
3. The line itself is the zero line of `F = height - lerp(height A, height B, t) + pull * n`. It follows the contour with an even climb, round spurs and into hollows. Because the pull grows with the distance `n` from the straight line, F has opposite signs on both sides at every t, so the line cannot break. Distance to the trail is F over its slope: no search.
4. Up to three strands part (2 to 7 m) and join on open slopes steeper than 10 to 25 %. Tread 40 to 50 cm, 3.5 cm deep with raised edges, cut into the slope and filled below it. Both keep the mean across the trail.

`Net::new` needs about 1,600 heights and 100 hashes once per level-15 cell. After that a place costs one length per nearby trail and no hash; the ants cost at most 45 hashes (18 on average, the comparison stops early) and 1 or 2 square roots.

Cost on pod 6 (busy, one core, indicative): a net 145 us with cheap heights, `trails` 0.7 us and `ants` 0.6 us a place.

## Ant discs: how

Each level-20 cell (8 to 9.5 m) draws a number; it has a nest if its draw beats its four neighbours' (one cell in five, whole numbers only). The nest sits anywhere in the middle 44 % of the cell each way. Disc radius 0.7 to 1.7 m (mean area 4.8 m2), ragged edge, gravel cone 0.3 to 0.94 m across and 5 to 23 cm high. Dry deep soil below 1,800 to 2,200 m and under 15 to 35 % slope: the range is an estimate.

## Tests
Run: `rustc --edition 2024 -O --test layers/terrain/src/landforms/traces.rs`. Limits were set before the first run, except where a line says so.

| Test | Limit | Result |
|---|---|---|
| Trails on made hills (slopes to 31 degrees) arrive at B | 98 % | 47 of 47 |
| Grade along the trail over 8 m | p50 < 0.12, p90 < 0.30 | 0.108, 0.239 (ground: 0.385, 0.598) |
| Saddles have a used trail | all | 23 of 23 |
| Saddles with a lower joined node have a trail down to it | 90 % | 19 of 19 |
| Bare width of a single trail | 0.35 to 0.65 m | 0.45 m (published mean 0.51) |
| Bare spots away from any trail that arrives | 1 % | 6 of 1,193 |
| Two nets give the same trail on their shared edge | bit for bit | yes |
| Largest step over 2.3 mm across level-18 edges | 4 mm | 0.8 mm |
| Mean of a level-18 cell | 4 mm | passes |
| Bare share of trails seen at 1 m and 2 m footprint | 25 % | -3 %, -8 % |
| Nests per ha, disc area, nearest neighbour | 25 to 41, 4.8 +- 0.4 m2, 10.6 to 13.6 m | 31.6, 4.82, 12.1 |
| Bare share of discs against `ants_mean` | 12 % | 1.37 % against 1.38 % (published 1.87 % at 37 per ha) |

The saddle test first asked for a trail to lower ground from every saddle and failed with 19 of 23. The other four are passes on the floor with no lower node next door: they have trails, all going up. I changed the question, not the limit.

On real coarse ground (16 m means of the 1 m lidar, both windows `test`, 896 m square, nothing was fitted to them):

| Window (UTM km) | Trails that arrive | Length | Grade p50, p90 | Ground p50, p90 | Stray bare spots |
|---|---|---|---|---|---|
| Foothills 433.5, 4505.5 | 12 of 12 | 42 m/ha | 0.108, 0.212 | 0.259, 0.667 | 12 of 6,619 |
| High Wasatch 441.5, 4497.5 | 10 of 10 | 29 m/ha | 0.164, 0.264 | 0.543, 0.899 | 61 of 5,083 |

Lidar cannot check single trails: 40 cm is under its 0.5 to 1 m grid. It gives the ground the trails are laid on.

## Tried
- Pull with one fixed strength: 2 of 47 trails ended in a loop where the ground leans the other way near one end. Fixed by measuring that lean at build time (`against`) and pulling harder there.
- Hollow at the height of the saddle: trails stayed level and did not go down. Now 20 m lower.
- Lean measured at 5 places from 1/6 to 5/6: short stray strips near the ends on the Wasatch window. Now 7 places from 1/12 to 11/12.

- One ant cell of 16 to 19 m with 80 % filled and 0.3 of a cell of play: all counts right, and rows and columns plain to see from above. Now a contest between neighbours in 8 m cells.
- Straight line as the pull: on level ground trails looked drawn with a ruler. Now a bow of up to a sixth of the length.

## Where it can be used
Not in the height pages: a level-23 cell is 1.1 m, a tread 0.45 m and a cone 0.6 m. What one sees is the bare share, so `cover` belongs to the ground colour and to grass and litter density. For a shader, `walk` gives each trail as a line of points: a level-15 cell holds about 10 to 20, which fit the segment lists that rivers already use.

## Open
- `trails` still draws short stray strips near some nodes (1.2 % of bare spots on the Wasatch window, over the 1 % the made hills keep). Lines from `walk` have none.
- Trails can meet in a sharp hairpin at a node; real ones join in a Y.
- Rills below bare ground and drift lines at flood edges: not built, and no measured sizes found.
- Real trails merge into few wide ones near water and salt; here use does not add up at a node.
- The grade a trail takes on steep ground is an estimate until Reichman and Aitchison 1981 can be read.
