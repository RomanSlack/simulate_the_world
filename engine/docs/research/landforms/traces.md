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

`Net::new` needs about 1,600 heights and 100 hashes once per level-15 cell. After that a place costs one length per nearby trail and no hash; the ants cost 9 hashes and up to 9 square roots.

## Ant discs: how

At most one nest per level-19 cell (16 to 19 m), in 80 % of cells, moved by up to 0.3 of a cell. Disc radius 0.7 to 1.7 m (mean area 4.8 m2), ragged edge, gravel cone 0.3 to 0.94 m across and 5 to 23 cm high. Dry deep soil below 1,800 to 2,200 m and under 15 to 35 % slope: the range is an estimate.

## Tests
Run: `rustc --edition 2024 -O --test layers/terrain/src/landforms/traces.rs`. Limits were set before the first run, except where a line says so.

| Test | Limit | Result |
|---|---|---|
| Trails on made hills (slopes to 31 degrees) arrive at B | 98 % | 47 of 47 |
| Grade along the trail over 8 m | p50 < 0.12, p90 < 0.30 | 0.106, 0.231 (ground: 0.382, 0.597) |
| Saddles have a used trail | all | 23 of 23 |
| Saddles with a lower joined node have a trail down to it | 90 % | 19 of 19 |
| Bare width of a single trail | 0.35 to 0.65 m | 0.45 m (published mean 0.51) |
| Bare spots away from any trail that arrives | 1 % | 3 of 1,135 |
| Two nets give the same trail on their shared edge | bit for bit | yes |
| Largest step over 2.3 mm across level-18 edges | 4 mm | 0.8 mm |
| Mean of a level-18 cell | 4 mm | passes |
| Bare share of trails seen at 1 m and 2 m footprint | 25 % | -3 %, -8 % |
| Nests per ha, disc area, nearest neighbour | 25 to 41, 4.8 +- 0.4 m2, 10.6 to 13.6 m | 31.4, 4.79, 12.9 |
| Bare share of discs against `ants_mean` | 12 % | 1.49 % against 1.38 % (published 1.87 % at 37 per ha) |

The saddle test first asked for a trail to lower ground from every saddle and failed with 19 of 23. The other four are passes on the floor with no lower node next door: they have trails, all going up. I changed the question, not the limit.

Lidar cannot check single trails: 40 cm is under its 0.5 to 1 m grid. It gives the ground the trails are laid on.

## Tried
- Pull with one fixed strength: 2 of 47 trails ended in a loop where the ground leans the other way near one end. Fixed by measuring that lean at build time (`against`) and pulling harder there.
- Hollow at the height of the saddle: trails stayed level and did not go down. Now 20 m lower.
- Lean measured at 5 places from 1/6 to 5/6: short stray strips near the ends on the Wasatch window. Now 7 places from 1/12 to 11/12.

## Open
- Rills below bare ground and drift lines at flood edges: not built, and no measured sizes found.
- Real trails merge into few wide ones near water and salt; here use does not add up at a node.
- The grade a trail takes on steep ground is an estimate until Reichman and Aitchison 1981 can be read.
