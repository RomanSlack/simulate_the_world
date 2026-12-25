# Next foliage train: what is on `swarm/next-foliage` (2026-12-25)

**NOT LOOKED AT, NOT TIMED.** Nobody has judged a picture of these lanes together, and no frame time exists. One test is red (see Checks). A branch to build, look at and push as the first foliage train of the next session; it was never pushed to `swarm/2026-12-25`.

**First jobs, in this order**
1. fix-treeshade is NOT in: far brush still has no shadow from tall trees (a loss of the swarm branch since F9). The lane failed looker 6: a dark sheet over near ground at the fir stand. Likely cause, not proven: `shade_on_shrub` also acts near the camera, where `light.sun_vis` has traced the same trees already. Try first, in `app.slang`: `over = lerp(1.0, over, smoothstep(180.0, 255.0, length(p)))`, then render the firs and vv014. It was merged here and reverted (a04c9b6a2), so revert that revert first; merging the lane again brings nothing.
2. Decide the red test: Douglas fir's holes (col-trees) against its outline (conifer-near).
3. Exclusive timing, then the ten views with a judge. The swarm branch alone is already over 10 ms p99 in seven of nine timed views (L40S, lead, 01:33), and this branch adds plants.

Base: `20bc0de61` of `origin/swarm/2026-12-25` (T12).

## In, in this order

| Lane | Commit | Verdict | What it changes |
|---|---|---|---|
| sage-sunfine | 3abdbe13 (contains sage c9e71aa1 and plant-shadows a45bbeb4) | approved, reviewer 4 | grown sagebrush, rabbitbrush and bitterbrush to 300 m (ADR 0126), also in the fine sun map |
| valley-trees | c1b18304 | approved, reviewer 1 | cottonwoods with a history (veteran, young, leaning, suckering), canyon trees on mountain streams, greener undersides |
| wind | ed4c8505 | approved, reviewer 1 | ridges lively, hollows calm, blades tremble with the wind speed |
| col-trees | 49dfcabe | code read by reviewer 4 up to d1e64dd1; look still open | measured numbers for eleven trees that already exist |
| view-ridge-3 | 53782f11 | approved, reviewer 3 | small dark bushes in the joints of bare rock |
| grass | c5081b4e, 2252cd44, a73152a4 | approved, reviewers 2 and 1 | haze, sky and clouds behind thin blades, far tufts by species and with the canopy's stand shade |
| col-rocks | fe554bc2 | approved by reviewer 1 on condition that the app compiles | brightness by rock formation, ragged border between rock types (ADR 0253) |
| col-herbs | 9ba443bd | approved, reviewer 4; lead 4: time it before a push | ten measured grasses and sedges, ten forbs, bracken; forbs stand in leaf before and after bloom |
| conifer-a-pop | dbbab062 | approved | the conifer map arrives earlier in the Dive (200 instead of 480 frames) |
| conifer-near-trees | a73a7afe | approved at f6c4713ef, reviewer 3 | furrowed bark, limbs with collars, crowns spread between the whorls |
| conifer-b | 0ddbfc0a (hand-overs 3 and 4) | approved, reviewer 4 | the tree map follows the 2013 lidar cover, closed stands are mixed |
| flowers | 88a6af64 | approved, reviewer 4 | far bloom on alpine ground, blade zoom, far leaves at the ground's brightness |
| fix-streams-2 | 265e080d | on condition, reviewer 2 | canyon cottonwoods 8 to 14 m, the stand keeps canyon streams |
| perf-plants-2 | 0da9b5da | approved | near shrubs with indexed leaves, far shrubs skip hidden pixels |
| cost-steppe | 82db5198 | approved, reviewer 2, after one app start | the steppe finds its nearest plant without the march, same picture |
| audit-conifer | 0b470ec6 | approved, reviewer 4 | map trees stand at their stem's height and keep their tone from far to near |

The lead added view-ridge-3, grass, conifer-a-pop, conifer-near-trees, conifer-b, flowers, fix-streams-2 and perf-plants-2 between 01:06 and 01:25; cost-steppe and audit-conifer come from reviewer 2's CLEAN-PILE-5. The aspen groves stay off (`STW_ASPEN=1` turns them on). `STW_STEPPE_SHRUBS=0` turns the grown sagebrush off.

## Conflicts and hand edits

- **trees-broadleaf `crown.rs` (valley-trees x col-trees).** valley-trees moved the leaf bunches of a shoot into one function, col-trees changed one number in the old copy (peachleaf willow's hanging blades). Kept: the function, with col-trees' `pull` in it. So the suckers of a willow hang too.
- **trees-broadleaf `species.rs` (valley-trees x col-trees).** Fremont cottonwood: blade 0.07 m by 1.15 from col-trees, underside (0.160, 0.195, 0.112) from valley-trees. Narrowleaf: underside (0.170, 0.200, 0.120) from col-trees, whose table names it. `forms/fremont_cottonwood.rs` now holds 0.112 as well (was 0.140), because the test `forms_match` compares the two.
- **grass `grass.slang`, `wisp_vertex`.** `tone` from the lane, `cured` from the swarm branch (with the seed head factor), as reviewer 2 wrote.
- **app `app.slang` and `thin_blades.rs`.** The texture `finished` sat on binding 40, which `season_ground` has. Moved to 50. Git shows no conflict there.
- **Water and steppe shrubs, no conflict mark.** The fixes train made near shrubs keep out of creeks. The new steppe shrubs did not know the rule, so sagebrush could stand in a creek with `--rivers`. `SteppePlacement::keep_out` now does the same (own commit).
- Logs (`experiments.jsonl`), READMEs and the gallery index: both sides kept.
- Deleted files against the swarm branch: none. The three hand-over files are there.
- **conifers `shoots.rs` (col-trees x conifer-near).** Droop, lift, bough angles and the share of hanging shoots by height stay as measured by col-trees. Shoot spacing, the wider scatter and the lane's step in hang (+0.05 to +0.10) come from conifer-near. **Nobody has seen this mix.**
- **conifers `map.rs` (view-ridge-3 x conifer-b).** Cover, openings and sizes of trees from conifer-b; the bushes in the joints of bare rock stay as the second choice of a cell where no tree stands.
- **flowers (col-herbs x flowers).** As reviewer 4 wrote: the far brightness, the shade line, `flowers.tint` and the weight of aspen ground from flowers; the species table, five layers and the days in leaf from col-herbs. So the lupine is col-herbs' measured one. The title of commit ac6231b52 says "darker lupine": that is wrong, it did not come in.
- **F12 x valley-trees and col-trees.** Aspen crown bases and the far wood ring from the train, life stages from valley-trees; the choice between the two cottonwoods comes before the tilt limit.
- **shrubs `pass.rs` (perf-plants-2 x one-light), no conflict mark.** The new list of reads lacked `terrain.normal`, which the pass binds at 12. Added.
- **app `app.slang`, `beside_blade`.** Joining F12 lost half of its snow speck fix (8a0b2351): the helper searched a full circle again. Now flat, as in the train. It also serves the sky behind thin blades: check the skyline in one owner and one snow picture.
- **Douglas fir and canyon trees, found by the tests.** Douglas fir's shoot spacing went back from 0.062 to 0.052 m, because col-trees already thins its boughs. The canyon test allowed no tree over 14 m; it now says so of cottonwoods, and 14.5 m for the rest (col-trees' measured box elder).
- **Compared with the tip 20bc0de61 at the end** (app.slang, engine.rs, glue.rs, shrubs, grass, trees, stand): every line of the tip that is gone was replaced by a lane, no test function is lost, no file is deleted.

## Places where two lanes meet and no test speaks

- **Cottonwoods in canyons.** About one canyon cottonwood in six at 1,700 m is a Fremont by col-trees' split. Since fix-streams-2 it keeps the canyon range of 8 to 14 m. From 600 m to 3 km both the stand and the placed trees draw these streams. Look at olympus-air near (1380, 610) and vv014 near (820, 1170).
- **Bushes on rock.** conifer-a-scrub (6f305f5f) draws the same plants a second way. Do not take it together with view-ridge-3.
- **Sagebrush height.** Sage draws up to `SAGE_H_M` 0.85 m; the steppe past 300 m averages about 0.51 m. A step at the hand-over is likely.
- **Grass and sage.** The fine tufts between the new bushes were tuned without them, and col-herbs raises steppe tufts from 23 to 31.8 per m2 on top.
- **Near conifers.** Three species were already 7 to 28 % narrower than their far spire with conifer-near alone; port-conifers' `fit_crown` belongs with it. Fly `bench/paths/conifer-handover.path.toml`.
- **Kept sun maps.** conifer-near drops casters whose shadow cannot reach this view. A lane that keeps a sun map over several frames (fast-sunmaps) would lose shadows after a turn.

## Out, and why

| Lane | Commit | Reason |
|---|---|---|
| col-shrubs | 811f1620 | its own hand-over says not to merge before its test result and an app build are filled in; both were empty. The merge is done by hand and parked on `swarm/next-foliage-shrubs` (a12e3f4bf, from an older state of this branch, never compiled). Off by default there. |
| litter-union | 4553d16e | never handed over, still a draft. Its trial merge conflicted only in the gallery index. |
| conifer-a-scrub | 6f305f5f | the same bushes as view-ridge-3 |
| valley-floor | e85c77d3, 3c5e9150 | on hold: black-blue bushes under a cloud |
| deadwood | de9854a8 | no reviewer, tests not run on merged code; stumps in creeks, a stall every 36 m |
| motion | 36310463 | needs a reviewer and the stand tests |
| fix-treeshade | 24045f68 | failed looker 6, reverted: first job above |
| audit-grass-2, shrubs | 53bdca5a, d9fe8d9e | approved on conditions (tests, one start, a look) that could not be met any more |
| fast-twice, autumn, test-ground, xc-conifers, xc-grass, xc-broadleaf | 3a1b5560, 7314aeb4, e49f75e2, 490bc555, 90985445, 0d6b4878 | too late. Order for the rest: reviewer 2's `merge/CLEAN-PILE-5.md` |

## Checks

On pod 7, 01:25 to 01:35, CPU only (`STW_SKIP_GPU=1`: GPU tests did not run). Clippy was not run.

| What | On | Result |
|---|---|---|
| `cargo check --workspace --all-targets` | a6b812a0f, the last code commit | pass |
| release build of `stw-app` | a6b812a0f | pass |
| tests stw-trees-conifer-stand | a6b812a0f | **1 fails**, see below |
| tests stw-app, stw-ecology, stw-materials, stw-micro-plant, stw-wind | a6b812a0f | pass |
| tests stw-trees-broadleaf, stw-flowers, stw-shrubs, stw-grass, stw-geology | the sources of 473895073 | pass; no later commit touches these crates |
| stills owner and vv001 | a6b812a0f | rendered, only to prove that the app starts |

**Red: `shoots::tests::crowns_hide_their_outline`.** Douglas fir, variant 0, 10 m tall, hides 0.59 of its outline, the test asks for more than 0.60 (0.57 before the spacing change). Spacing 0.043 gives 0.59 as well, so the holes measured by col-trees (46 % of the low boughs missing, before 22 %) decide it. The test stops at the first tree, so others may fail too. The limit was not lowered: choose between the measured holes and the full crown with a picture.

GNU ld and build scripts crash at random on pod 7 (signal 11). Such a failure says nothing about the code: repeat it.

## Looks still missing

- The other eight views of the review set on this branch, and a judge for all ten, against the swarm branch.
- owner-lowsun, owner-ground, vv001 and vv009 at full size: sagebrush, thin blades and far tufts change the same pixels there. vv009's far field alone gets 6 to 8 % darker by the grass step.
- One view from 30 m up over the steppe (the line at 300 m, sage's known fault 1).
- olympus-air and vv014: canyon trees, conifer outlines, bushes on rock and the rock's formations together. col-rocks was never seen with the scrub of ADR 0120 that is in the swarm branch.
- Snow with grass once (thin blades and the snow behind them). Dark poles near the camera in snow are an open fault of the swarm branch.
- A walk through 1 km to 600 m (bushes on rock: domes far off, small firs near by) and a windy clip.

## Timings still missing

Nothing on this branch was timed on the RTX 4070 SUPER, and nothing at all with an exclusive lock. Known, all from shared cards and one lane at a time:

| Part | Indicative cost |
|---|---|
| steppe shrubs, camera and both sun maps | 0.83 ms owner-ground, 1.65 ms owner-lowsun (RTX 4090), 3.6 ms seen at vv009 |
| conifer shoots, closest view | 3.57 to 4.35 ms (RTX PRO 4500) |
| thin blades | 0.04 ms, resolve + 0.03 to 0.04 ms (L40S) |
| broadleaf draw | vv014 0.044 to 0.058 ms, olympus 0.19 to 0.23 ms (L40S) |
| bushes on rock, wind, rock formations | not measured |

Placing all steppe plants happens on the drawing thread when a descent first comes under 300 m, and growing them adds 3 to 4.5 s at the start. Measure that frame.

## Data

col-rocks shows its formations only with `$STW_DATA/derived/geology/formation/v1/` (F18.form 3.7 MB, formation.json). They are on pods 3 and 7, not on the desktop, and the engine does not say that they are missing. Rebuild: `layers/geology/tools/build_formation.py`.
