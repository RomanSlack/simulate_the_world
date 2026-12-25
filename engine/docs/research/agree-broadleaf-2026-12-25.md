# Broadleaf trees: do the near and far forms agree? (2026-12-25)

Lane `agree-broadleaf`, read at swarm commit 40c8a450 and later. **Version 1: numbers that follow from
constants and the June table only. Mean colours by sun height, cover by view and cloud shade come
from the CPU harness (`layers/trees-broadleaf/tests/agree.rs`) and are not in yet.**

## Forms

| Form | Where | Range | Hand-over |
|---|---|---|---|
| Near leaves, every leaf | `trees-broadleaf/shaders/leaves.slang` `leaves_vs`, `leaves_fs` | until a leaf is about 1.5 px | count falls with height in pixels, size grows, leaf area kept (`leaf_lod`) |
| Leaf clusters (merged leaves) | same, `resolved` under 1 | to 2,550 m | sun flecks go to their mean as leaves merge |
| Limbs and trunk | `broadleaf.slang` `bark_fs`, 3 levels | to 2,550 m | by height, 350 and 70 px |
| Thinned aspen stems | `pass.rs` `set_frame`, `place.rs` `clone_keep` | 230 m to 3 km | share 230 m / distance, each stem wider by the root of its inverse |
| Shade between trees | tree sun map, 256 m | 0 to 205..250 m | then only the tree's own crown density: neighbours stop shading each other |
| Canopy behind the stems | `trees-conifer/stand/shaders/stand.slang`, weight `w` | 240 to 700 m, full beyond | aspen only |
| Far crowns and statistics | `stand.slang`, `aspen_far.slang`, forms in `stand/src/lib.rs` | to 30 km | the mean is pinned to the ground albedo |
| Forest share of the ground colour | terrain June albedo, replaced to 80% by `ASPEN_JUNE` in groves | everywhere | |

## Aspen: what is wrong in the far form, from constants

| | Near | Far (`STW_ASPEN=1`) | Off by |
|---|---|---|---|
| June colour, red green blue | leaf 0.050 0.074 0.033, green over red 1.48 | `ASPEN_JUNE` 0.039 0.042 0.022, green over red 1.08 | green over red -27% |
| the same against this community's own June median (30 m satellite, ids 4 and 19) | 0.041 0.061 0.025 and 0.043 0.064 0.028, green over red 1.48 and 1.47 | as above | green -31%, red -5%, blue -13% |
| Crown radius | 1.8 m at a 12.5 m tree (0.145 of height) | 2.2 m | +21% |
| Crown length | 4.8 m (top 38%) | 8.0 m (`b` 4.0) | +68% |
| Crown outline from the side | 13.5 m2 | 27.6 m2 | about 2 times |
| Stem width past 230 m | 1 | 1.7 times at 700 m, 3.2 times at 2,350 m (drawn stems) | plates on stilts |
| Standing dead share | 21% on average, leafless | none | far cover too full |

`ASPEN_JUNE` is one airborne spectrum (`canopy_aspen`, measured-optics.md). **Correction to version 1:**
it is not an odd sample. All airborne forests in that table are low in green (spruce-fir 0.026 0.025
0.015, green over red 0.96), while the June satellite table gives 1.44 for mesic mixed conifer. The two
sources differ by about 1.4 to 1.5 in green over red for conifer and aspen alike; which one is true
is open (band values used as colour against a spectrum converted to Rec.709 is a likely part of it).
What stands: all ground around a grove uses the June table, so the airborne colour makes a step at the
grove edge and against the near leaves. Working conclusion, for agreement and not as a claim about
true colour: the far grove should keep the terrain's own June colour.

Lane `aspen` has already removed the wide stems (true size, trunks leave at 450 to 700 m) and lowered
the autumn colour; both are on its branch, not merged.

## Cottonwood, box elder, willow

- Far form: one spheroid, radius 4 m, crown 5 to 15 m. Fremont cottonwood near: radius 9.5 m at 20 m.
- Valley riparian (id 12) has a June median cover of 0 in the stand, so groves drawn at a cover of
  0.62 end at 2,350 to 2,550 m with nothing after them (found by audit-continuity).

## Not covered

Species 7 to 9 (maple, birch, cherry), snow, leaf-off.
