# Next foliage train: what is on `swarm/next-foliage` (2026-12-25)

A branch to build, look at and push as the first foliage train of the next session. It was never pushed to `swarm/2026-12-25`. Nobody has judged a picture of the lanes together.

Base: BASE_COMMIT of `origin/swarm/2026-12-25`.

## In, in this order

| Lane | Commit | Verdict | What it changes |
|---|---|---|---|
| sage-sunfine | 3abdbe13 (contains sage c9e71aa1 and plant-shadows a45bbeb4) | approved, reviewer 4 | grown sagebrush, rabbitbrush and bitterbrush to 300 m (ADR 0126), also in the fine sun map |
| valley-trees | c1b18304 | approved, reviewer 1 | cottonwoods with a history (veteran, young, leaning, suckering), canyon trees on mountain streams, greener undersides |
| wind | ed4c8505 | approved, reviewer 1 | ridges lively, hollows calm, blades tremble with the wind speed |
| col-trees | 49dfcabe | code read by reviewer 4 up to d1e64dd1; look still open | measured numbers for eleven trees that already exist |
| view-ridge-3 | 53782f11 | approved, reviewer 3 | small dark bushes in the joints of bare rock |
| grass | c5081b4e, then 2252cd44 | approved, reviewers 2 and 1 | haze, sky and clouds behind thin blades, far tufts by species and with the canopy's stand shade |
| col-rocks | fe554bc2 | approved by reviewer 1 on condition that the app compiles | brightness by rock formation, ragged border between rock types (ADR 0253) |
MORE_LANES

view-ridge-3 and grass were added by the lead at 01:06 and 01:10. The aspen groves stay off (`STW_ASPEN=1` turns them on). `STW_STEPPE_SHRUBS=0` turns the grown sagebrush off.

## Conflicts and hand edits

- **trees-broadleaf `crown.rs` (valley-trees x col-trees).** valley-trees moved the leaf bunches of a shoot into one function, col-trees changed one number in the old copy (peachleaf willow's hanging blades). Kept: the function, with col-trees' `pull` in it. So the suckers of a willow hang too.
- **trees-broadleaf `species.rs` (valley-trees x col-trees).** Fremont cottonwood: blade 0.07 m by 1.15 from col-trees, underside (0.160, 0.195, 0.112) from valley-trees. Narrowleaf: underside (0.170, 0.200, 0.120) from col-trees, whose table names it. `forms/fremont_cottonwood.rs` now holds 0.112 as well (was 0.140), because the test `forms_match` compares the two.
- **grass `grass.slang`, `wisp_vertex`.** `tone` from the lane, `cured` from the swarm branch (with the seed head factor), as reviewer 2 wrote.
- **app `app.slang` and `thin_blades.rs`.** The texture `finished` sat on binding 40, which `season_ground` has. Moved to 50. Git shows no conflict there.
- **Water and steppe shrubs, no conflict mark.** The fixes train made near shrubs keep out of creeks. The new steppe shrubs did not know the rule, so sagebrush could stand in a creek with `--rivers`. `SteppePlacement::keep_out` now does the same (own commit).
- Logs (`experiments.jsonl`), READMEs and the gallery index: both sides kept.
- Deleted files against the swarm branch: none. The three hand-over files are there.
HAND_MORE

## Places where two lanes meet and no test speaks

- **Cottonwoods in canyons.** valley-trees gives mountain streams narrowleaf cottonwood only, because 25 m Fremont cottonwoods stood on the slopes as pale giants. col-trees then splits both cottonwoods by height above sea level: 84 % narrowleaf at 1,700 m, 92 % at 1,900 m. So about one canyon cottonwood in six at 1,700 m is a Fremont again, now 14 to 20.5 m. Look at olympus-air near (1380, 610) and vv014 near (820, 1170).
- **Bushes on rock.** conifer-a-scrub (6f305f5f) draws the same plants a second way. Do not take it together with view-ridge-3.
- **Sagebrush height.** Sage draws up to `SAGE_H_M` 0.85 m; the steppe past 300 m averages about 0.51 m. A step at the hand-over is likely.
- **Grass and sage.** The fine tufts between the new bushes were tuned without them.

OUT_SECTION

CHECK_SECTION

## Looks still missing

- All ten views of the review set on this branch, against the swarm branch.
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
