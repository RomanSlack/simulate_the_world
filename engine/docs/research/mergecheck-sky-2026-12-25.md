# Did the merges keep what was approved? Sky, light, camera and app (2026-12-25)

Lane `mergecheck-sky`. Scope: atmosphere, clouds, weather, lighting-gi, celestial, ocean, camera-optics, render-core, time-slider, and `apps/stw`, `bench` and `tools`. State of the branches: 00:46. Everything was checked with git and by reading. No crate was built, no test run, no picture made. The one thing run was slangc on a pod (compiled cloud shader, below).

## Result

The swarm branch (first checked at 521029e00, then at each push up to 5d9e9faa3) holds the approved text in this scope. Three faults were found in round 1. The deleted hand-over files did reach the branch with foliage F8 and are back since 7069f21e1. The garbled test file in air-smoke and air-sum was repaired by its lane at 01:13 (72d1eff6c). Round 2 is below.

| Where | Finding | Repair |
|---|---|---|
| air-smoke, merge 3ef5af0dc; also in air-sum a7574d4ed | an assert landed inside the first comment of `atmosphere/tests/extra_aerosol.rs`; line 2 is no comment any more, so the test file cannot compile | put the one line back, text in `merge/changes/air-smoke-mergecheck.md` of the swarm folder |
| foliage F8, `mx-next-all` e65408156 and all that stands on it | three files of audit-continuity (67a85173) are deleted: `trees-conifer/stand/tests/handover.rs`, `shrubs/tests/handover.rs`, `tools/handover-audit.py`. First found by mergecheck-plants; came in through plant-shadows 1c2bbf135 and 3b49e1038 | `git checkout 521029e00 -- <the three files>`, as a commit of its own. The functions the tests call still exist in the stack with the same signatures |
| clouds, merge 1786cc1ee; also in fu-clouds and clouds-b2 | a leftover `clouds_common.slang.rej` was committed; the shader itself is right | `git rm` that file |

## What was looked for besides the merges

- Default switches, in the tip and in `mx-next-all`: local light off, taau rest clip `[0, 1]`, viewing camera off, sage off, rivers only on request. None turned back.
- Passes in `engine.rs`: 13 `graph.add_pass` lines in the tip and in `mx-next-all`, none twice, none missing.
- `views.json` (mountains, snow), `gpu-lock` and `remote` are the same in 13189f18 and the tip.
- Shader binding numbers: no new repeat within a file in train-clouds, bundle-sky-2 or bundle-fixes.
- Compiled cloud shader `clouds/shaders/gen/test_density.spv`: compiled again with slangc 2026.23.1 and compared byte by byte, fresh in 6d5471657, f2446f239, 05fe2ee7e and in a trial merge of the tip with bundle-fixes.
- The camera against fast-post (a2f3c67a3), the hardest hand merge of the night: read in full, right. The direct pipeline has its binding 9, is off when glare or lens geometry is on, and `exposed()` reads through the lens.
- Reviewers' conditions still in `mx-next-all`: the scattering scale, `sunset_share`, both cirrus fixes and the ridge line.

## Looked like a loss, is none

- `apps/stw/src/wind.rs` and `weather/shaders/crown.slang` are gone: the wind lane moved or removed them itself (ab8536f5f).
- The fitted twilight gain is gone (0f18ff203): replaced on purpose by the denser scattering table.
- The cloud test `valleys_between_billow_lobes_lift_the_cloud_base` is gone: the clouds lane replaced it in 1dab84192.
- `STW_VIEWS` of the winter lane is gone (0efa50f5c): `--poses` of the swarm branch does the same.
- `lens blur` is 0 instead of 1 in a camera test (0d3fabe71): off by default, as the merge says.
- ffde84fc3 lacks a closing brace, but it is a reviewer's trial. The real merge 17c36d422 has it.

## Method and limits

1. `git show --remerge-diff` for every merge below, one at a time, on the paths of this scope. It shows what a person or rerere put in place of git's own result.
2. For all merges of the sky trains, on the whole engine tree, and for the foliage and terrain trains and 33 waiting merges on this scope: lines a lane added that are missing after the merge or at the tip, and removed lines that came back. Each hit was traced to the commit that changed it.
3. Deleted files and vanished tests, tip and bundles against 13189f18.

Not covered: README and log text, merges made after 00:46, and whether a clean merge of two approved changes looks right. A clean merge can still be wrong in meaning; only a build and pictures show that.

## Round 2: before and after each push (00:56 to 01:36)

Each branch was read for passes, flags and default switches in `apps/stw`, conflict marks, deleted files and unread hand merges. "Joined" means a trial merge with `git merge-tree`, then a comparison line by line: did a line that either side added vanish, did a line it removed come back. Nothing was compiled.

| Branch | Commit | Result |
|---|---|---|
| swarm tip, foliage F8 | 217f56070 | lacked the three handover files; passes, flags, defaults right |
| swarm tip, terrain T9 | 7069f21e1 | clean, handover files back |
| sky train S7, before its push | fdeae9998 | clean against both sides. Holds night 7d124bbb; the approval names 3cee8890e instead (comes with bundle-sky-f) |
| camera-wb | a079d3bec, 27d1773b9 | whole in bundle-sky-f: `wb_keep: 0.7`, `--clean-camera` sets 0 |
| bundle-sky-f | 73a355b18, 31fa72613 | hand merges right; the second commit repairs the sun on land mirrored in lakes. No clouds lane, goldenhour or agree-rock in it |
| mx-build | a267764bc | FAULT: aspen groves on by default (`ecology/src/clones.rs:22`), against lead 4's decision of 00:54. The clouds revert 24850d018 took nothing else with it |
| mx-build | d1ce7c85c | the fault is repaired (584a02bb5) |
| mx-next-all, col-herbs, col-shrubs, col-trees | 86b057a0d and others | the same aspen fault; repaired in the three col stacks by 01:27, still in mx-next-all, which is not to ship |
| bundle-fixes | 5224e7812 | clean by itself; `STW_TAA_DIRECT` is new |
| bundle-green-4 | 23adf0028 | clean, aspen off |
| train-foliage-f9b | 4361d187b | clean, `STW_DEADWOOD` is new |
| bundle-cliffs | ac84e0964 | clean, `STW_CLIFFS` is new |
| train-terrain-t10 | ce3f3c735 | clean in `apps/stw` |
| air-smoke, air-sum | 3b96250ab, 5f4ebae2d | FAULT still there: garbled head of `atmosphere/tests/extra_aerosol.rs` |
| bundle-sky-f with T9 and S7 | acd9501cc | clean; `sun_h` with `e_ref/e_norm`, `tree_near` and both read lists joined right |
| swarm tip, foliage F9 | 4361d187b | clean |
| swarm tip, fixes train | 5d9e9faa3 | clean; hand merge 536cd3b39 (`engine.rs`, season field) right |
| sky train S8, first state | 1f18fea65 | clean, but behind the fixes train |
| sky train S8, on the fixes train | dce250f47 | clean; `camera-optics` letter for letter as in mx-build, `wb_keep: 0.7` |
| bundle-green-4, newer | 692efbbf5 | clean; joins the tip 5d9e9faa3 without a code conflict |
| mx-build, newer | a6294b6e5 | clean; one bench commit |
| air-sum, newer | 80f69dfe1 | FAULT still there at that time, see the last row |
| swarm tip, sky train S8 | dce250f47 | pushed 01:17, clean before and after |
| foliage F11 | ee98bd822 | clean; near blades keep `plant_sky` and `sun_height_k` when joined with S8. Commit 8a0b23519 had no picture of its own when it was merged |
| bundle-green-4, newest | 52345e060, 2a48e27a1, aafd6d8fa | clean, tip inside |
| terrain T11 | a8ae6bd81, 9389673f2 | clean; hand merge 09622c4a8 keeps the slopes ground first and the scrub line after it |
| swarm tip, terrain T11 | 9593b6c34 | clean; stands on a8ae6bd81, so without the small-stones commit 9389673f2 |
| sky train S9 | fe1f8cb4d | clean; audit-lighting only, which F12 holds too |
| bundle-snow-2 | 5c56598b3 | clean; joins the tip and F12, only the gallery index needs both sides |
| swarm tip, foliage F12 | b3ce2b37b, 8a17a9bef | clean |
| terrain T12 | 20bc0de61 | clean; test code only |
| air-sum, air-smoke, repaired | 2a6268008, fed11ed96 | the garbled test file is right again (72d1eff6c). Shaded air is off by default since 5e33ab25a, and still off after merge 32e241b08 |

### Joins tried

- S7 with bundle-green-4, with foliage F9b and with bundle-cliffs: no conflict in code, nothing lost.
- S7 with bundle-sky-f: `engine.rs` keeps `tree_near` and sky-f's `sun_h: beam.colour.map(..e_ref/e_norm..)`. Plain `beam.colour` is wrong once night 97134904 is in, and gives no error. The read lists in `shrubs/src/pass.rs` and `trees-conifer/stand/src/pass.rs` take the names of both sides.
- mx-build with bundle-sky-f: only those two read lists. Texture bindings do not collide (season 10 and 11, one-light 12).
- S7 or bundle-sky-f with bundle-fixes: `camera-optics` whole from mx-build, not by the recipe of 00:26 in `merge/conflicts.md`. `engine.rs` from `let geology` to the end of `let shrubs` from mx-build: its `season_field` still stops on damaged data, the tip's `.ok()` hides that error.
- The note that mx-next-all could mix in old glare does not hold: the line stands inside `if (P.dims.z == 0u)` (`optics.slang:622`).

### The state at the end: 20bc0de61

- Compared with 521029e00 (the tip of round 1): 13 passes, no flag gone, 15 new ones, all defaults as decided (aspen groves, sage, rivers, local light and viewing camera off; `wb_keep: 0.7`). Only `apps/stw/shaders/terrain_shade.slang` is deleted, its function lives in `one_light.slang`.
- For S7, bundle-sky-f, bundle-green-4, bundle-fixes, slopes, audit-lighting, one-light, camera-wb and night 3cee8890e, every line of theirs that is missing in `20bc0de61` was looked up. Each one was replaced by a newer version of its own lane or by a repair read above. No approved line is lost.
- Merge 3b49e1038 took `canopy_plants` and the meltwater block out of `app.slang`. Both are back in the tip (lines 172, 1208 and 1274 to 1281).
- The eight foliage merges that round 1 had read only in part were read for `apps/stw`: right, apart from 3b49e1038, see above.
- bundle-snow-2, audit-geodesy, the air lanes, the clouds lanes, goldenhour and `mx-next-all` are not in this tip. `mx-next-all` still plants aspen groves by default; `col-herbs`, `col-shrubs` and `col-trees` have been repaired since.
- Known limit: this is reading. A clash that leaves no trace in the text shows only in a build, a test or a picture.

## All merges checked

"clean": the merged text in this scope is git's own result. "by hand, kept": differs from it, read in full, nothing approved lost. "by hand, in part": differs, not read in full by this lane (mostly plant merges, which are mergecheck-plants' part).

| Merge | Time | Subject | Result |
|---|---|---|---|
| 761017b91 | 24 21:14 | Merge remote-tracking branch 'origin/swarm/conifer-a' into swarm/conifer-near | clean |
| 9e1fda8f9 | 24 21:23 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/alpine | clean |
| eedbc5e04 | 24 21:26 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| 4b1ec3022 | 24 21:26 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/aspen | clean |
| 423741e54 | 24 21:27 | Merge valley-trees; aspen: straight leader, measured leaf optics, canopy closes behind thinned | clean |
| 0d3fabe71 | 24 21:27 | Merge camera-optics-0015 (photo signature, PR 18) into the swarm base; lens blur off by defaul | by hand, kept: main.rs, optics.slang, pass.rs |
| dcfed7635 | 24 21:27 | Merge swarm base into camera | clean |
| 4fbed2ea7 | 24 21:29 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/night | clean |
| be8b9de5e | 24 21:31 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/perf | clean |
| c75eb1a0a | 24 21:32 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| 79f9192dc | 24 21:33 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/gi | clean |
| 88a9b39c8 | 24 21:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/gi | clean |
| 0ad3a250c | 24 21:37 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/alpine | clean |
| 9629f4a33 | 24 21:38 | Merge origin/swarm/2026-12-25 into swarm/perf | clean |
| ce2a13bcf | 24 21:41 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-snowwater | clean |
| b063a44dc | 24 21:41 | Merge swarm base into terrain-a | clean |
| 5b11f0ba5 | 24 21:42 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/weather | clean |
| 20bb48d1e | 24 21:42 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/aspen | clean |
| 5dcc990c8 | 24 21:42 | Merge remote-tracking branch 'origin/audit-plants/aspen' into swarm/aspen | clean |
| 7d21b29a1 | 24 21:43 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/night | clean |
| aaa5ef546 | 24 21:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-continuity | clean |
| 4707726c2 | 24 21:44 | Merge the plant audit's shrub fixes | clean |
| c1c1d2f2f | 24 21:44 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| d88f33c41 | 24 21:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-skylight | clean |
| 3156b6c7d | 24 21:47 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/motion | clean |
| f7b3c05c5 | 24 21:47 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-light | clean |
| 76c0667e2 | 24 21:48 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/gi | clean |
| b731311ae | 24 21:50 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/valley-floor | clean |
| 3d1500766 | 24 21:50 | Merge swarm/conifer-a (28accbad) into the swarm branch | clean |
| ee16fc747 | 24 21:50 | Merge swarm/conifer-b (ee74af70) into the swarm branch | clean |
| 4c6b78515 | 24 21:51 | Merge origin/swarm/2026-12-25 into swarm/wind; single leaves answer the shared wind | clean |
| 0336c2645 | 24 21:51 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/clouds | clean |
| 6d6563b88 | 24 21:53 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/orbit | clean |
| b7fb3b74d | 24 21:54 | Merge origin/swarm/2026-12-25 into swarm/conifer-near | clean |
| 2f53abe0b | 24 21:58 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-water | clean |
| 45d095976 | 24 21:58 | Merge swarm/audit-plants (3bcc9002) into the swarm branch | clean |
| 0c9b04fdb | 24 21:58 | Merge swarm/audit-continuity (67a85173) into the swarm branch | clean |
| 2a39fa893 | 24 22:00 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/camera | clean |
| f042fdee0 | 24 22:00 | Merge remote-tracking branch 'origin/swarm/water-snow' into swarm/audit-water | clean |
| 55569190e | 24 22:00 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-streaming | clean |
| 843b372bd | 24 22:01 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/flowers | clean |
| 62e4a6b70 | 24 22:07 | Merge foliage train F1 (0c9b04fd) as the base for plant shadows | clean |
| 3913a276e | 24 22:07 | Merge swarm/valley-trees a37f6883 (far broadleaf shadow rings) | clean |
| 718ea963f | 24 22:07 | Merge swarm/shrubs aebfb915 (approved, near shrubs cast into the trees' sun map) | by hand, kept (app read in round 2): app.slang |
| 7c15b00a3 | 24 22:07 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| ef764ceed | 24 22:10 | Merge remote-tracking branch 'origin/swarm/audit-water' into swarm/water-snow | clean |
| 9629eb109 | 24 22:14 | Merge remote-tracking branch 'origin/audit-plants/conifer-near' into swarm/conifer-near | clean |
| 7db02bce0 | 24 22:16 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-antialias | clean |
| 32ab46422 | 24 22:16 | Merge remote-tracking branch 'origin/swarm/grass' into swarm/scout-antialias | clean |
| 7e8cab67a | 24 22:17 | Merge remote-tracking branch 'origin/swarm/water-snow' into swarm/scout-snowwater | clean |
| cfd61f34b | 24 22:18 | Merge remote-tracking branch 'origin/swarm/conifer-a' into swarm/conifer-b | clean |
| f3890e3a9 | 24 22:26 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/water-snow | clean |
| 0f18ff203 | 24 22:27 | Merge swarm/scout-skylight: scattering table directions crowded at the horizon; drop the fitte | by hand, kept: lut.slang, model.rs, twilight_table.rs |
| ac3a8cfa5 | 24 22:27 | Merge swarm/grass 51eca2c7 with the perf lane's indexed blades and canopy early-outs | clean |
| 2c7cf75e2 | 24 22:27 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| 043b8befd | 24 22:28 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/flowers | clean |
| d8b5e2d60 | 24 22:31 | Merge origin/swarm/2026-12-25 into swarm/clouds | clean |
| 2172becfc | 24 22:32 | Merge origin/swarm/2026-12-25 into swarm/night | by hand, kept: app.slang, engine.rs |
| 16adc5ec7 | 24 22:32 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-valley | clean |
| 3ead8eb09 | 24 22:34 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-streaming | clean |
| ff8079840 | 24 22:34 | Merge origin/swarm/2026-12-25 into swarm/valley-trees | clean |
| c1b0590e7 | 24 22:34 | Merge branch 'swarm/int-perf-grass' into swarm/perf | clean |
| 2dfc6989c | 24 22:34 | Merge origin/swarm/2026-12-25 (grass, valley-trees, sky train) into swarm/perf | clean |
| 82aa0cabe | 24 22:34 | Merge origin/swarm/2026-12-25 into swarm/conifer-b | clean |
| d733485b9 | 24 22:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/camera | clean |
| b6204f680 | 24 22:36 | Merge swarm/2026-12-25 into swarm/weather | by hand, kept: engine.rs |
| 20e468fda | 24 22:36 | Merge origin/swarm/2026-12-25 into swarm/valley-floor | by hand, kept: app.slang |
| 0dfa6322e | 24 22:36 | Merge remote-tracking branch 'origin/swarm/alpine' into swarm/view-lake; alpine: straight join | clean |
| 0db7b56ad | 24 22:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake | by hand, kept: build.rs |
| 7e14536d9 | 24 22:37 | Merge origin/swarm/2026-12-25 into swarm/plant-shadows | by hand, kept (app read in round 2): app.slang |
| 128271af8 | 24 22:37 | Merge origin/swarm/2026-12-25 into swarm/aspen (grass colours kept, brome and uncured forest g | clean |
| 62d0ef551 | 24 22:37 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/goldenhour | clean |
| 8c0f604f5 | 24 22:38 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/grass | clean |
| f7644b18d | 24 22:39 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-light | clean |
| 8fd2caac7 | 24 22:39 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-antialias | clean |
| 6ddbee1d8 | 24 22:39 | Merge origin/swarm/2026-12-25 into swarm/scout-skylight | clean |
| d3d13ae82 | 24 22:40 | Merge swarm/water-snow into the swarm branch (0b580521 approved) | clean |
| 2e6c4f04b | 24 22:40 | Merge swarm/audit-core into the swarm branch (497f9384 approved) | clean |
| d4c9e2bdd | 24 22:40 | Merge swarm/perf into the swarm branch (93889950 approved) | clean |
| 6352e36ee | 24 22:40 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| e25d480a6 | 24 22:40 | Merge origin/swarm/2026-12-25 into swarm/conifer-a | clean |
| c139efea4 | 24 22:40 | Merge swarm/conifer-a (c2cdcf57) into swarm/conifer-near | clean |
| 4eb152f4d | 24 22:41 | Merge swarm base into terrain-a: light's lateral page requests, terrain-a's 7 levels and 40 st | by hand, kept: horizon.rs |
| 9751e8500 | 24 22:41 | Merge origin/swarm/2026-12-25 into swarm/conifer-near; near snags snap at the spires' heights | clean |
| 850caa4dc | 24 22:43 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/alpine | clean |
| 86e0e7a49 | 24 22:43 | Merge remote-tracking branch 'origin/swarm/view-lake' into swarm/alpine | clean |
| 688e36a18 | 24 22:43 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/motion | clean |
| e12df9dc8 | 24 22:43 | Merge origin/swarm/2026-12-25 into swarm/wind; the grass lane's far wisps and snapped blades r | clean |
| 39a3556c5 | 24 22:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-valley | clean |
| af627a876 | 24 22:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-light | clean |
| 4dcfde84e | 24 22:44 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| f468bd66c | 24 22:45 | Merge origin/swarm/2026-12-25 into swarm/gi; leaves.slang back to the shared foliage light | by hand, kept: app.slang |
| 8b53a91f3 | 24 22:48 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/flowers | clean |
| 8d2910044 | 24 22:48 | Merge origin/swarm/2026-12-25 into swarm/valley-floor | by hand, kept: app.slang |
| 1fb5a3fb7 | 24 22:48 | Merge origin/swarm/2026-12-25 into the sky train | clean |
| 51ec4f1a9 | 24 22:49 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/orbit | clean |
| 85e77a201 | 24 22:50 | Merge swarm/optics into the sky train (a0774e50 approved, documents only) | clean |
| 90b891842 | 24 22:50 | Merge swarm/audit-light into the sky train (4ff06bca approved) | clean |
| 8cf52c20d | 24 22:50 | Merge swarm/audit-sky into the sky train (75c13613 approved) | by hand, kept: shadow.rs |
| 47dee3b95 | 24 22:50 | Merge remote-tracking branch 'origin/swarm/water-snow' into swarm/scout-snowwater | clean |
| 85f191e0d | 24 22:51 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake | clean |
| 87476220c | 24 22:51 | Merge remote-tracking branch 'origin/swarm/alpine' into swarm/view-lake | clean |
| 5f6802ce5 | 24 22:53 | Merge origin/swarm/2026-12-25 into swarm/autumn | by hand, kept (app read in round 2): app.slang |
| b21da497c | 24 22:53 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-streaming | clean |
| 1fe55742c | 24 22:53 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/conifer-b | clean |
| 1643311e3 | 24 22:55 | Merge origin/swarm/2026-12-25 into swarm/scout-skylight | clean |
| 6911cd3a4 | 24 22:55 | Merge swarm/aspen (2aaa59b9) into the swarm branch | clean |
| d0b38b8b9 | 24 22:56 | Merge swarm/shrubs (a2d7b620) into the swarm branch | clean |
| 66b8b78ba | 24 22:56 | Merge origin/swarm/2026-12-25 into swarm/night | by hand, kept: engine.rs |
| e85a33b60 | 24 22:56 | Merge origin/swarm/2026-12-25 into swarm/valley-floor | clean |
| 1124e3a4b | 24 22:56 | Merge origin/swarm/2026-12-25 into the sky train (3fdb2776) | clean |
| 04265f2cc | 24 22:57 | Merge swarm/motion into the sky train (37f1abea) | by hand, kept: engine.rs, main.rs, shadow.rs |
| 399e54982 | 24 22:57 | Merge swarm/scout-streaming into the sky train (b21da497) | clean |
| 6f793f3a7 | 24 22:57 | Merge swarm/orbit into the sky train (361f5c5b) | clean |
| 744959438 | 24 22:57 | Merge swarm/wind (e12df9dc) into the swarm branch | by hand, kept: engine.rs |
| 7a72892b6 | 24 22:57 | Merge swarm/grass (e8659542) into the swarm branch | clean |
| a41baa1f0 | 24 22:57 | Merge swarm/flowers (8b53a91f) into the swarm branch | by hand, kept: Cargo.toml, engine.rs, main.rs |
| 6f2dc71b1 | 24 22:57 | Merge swarm/scout-antialias into the sky train (ee702822) | by hand, kept: engine.rs, taau.rs, taau.slang |
| 507a80213 | 24 22:57 | Merge swarm/wetland (b24aaf1d) into the swarm branch | by hand, kept: Cargo.toml |
| f1e2a774b | 24 22:57 | Merge swarm/conifer-a (a1238c0b) into the swarm branch | by hand, kept: app.slang |
| 1addb8e49 | 24 22:57 | Merge swarm/2026-12-25 into grass; far slopes keep their sun | clean |
| d47d5d685 | 24 22:57 | Merge swarm/shrubs a2d7b620 into swarm/int-perf-shrubs2 | clean |
| 7d75f153a | 24 22:58 | Merge swarm/conifer-near (b8c872e7) into the swarm branch | by hand, kept: engine.rs |
| 1112321f7 | 24 22:59 | Merge origin/swarm/2026-12-25 into swarm/conifer-near; gallery images | clean |
| f6018722e | 24 22:59 | Merge swarm/valley-trees-with-aspen (4f009d78) into the swarm branch | by hand, kept: engine.rs |
| 3fe6ad47e | 24 22:59 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/weather | clean |
| 35acde368 | 24 23:00 | Merge origin/swarm/2026-12-25 into swarm/clouds | by hand, kept: pass.rs |
| 77b34c007 | 24 23:00 | Merge origin/swarm/2026-12-25 (13189f18, rock and boulders) into the foliage train | clean |
| 560fa5f7a | 24 23:00 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/grass | clean |
| 4ff67e093 | 24 23:01 | Merge origin/swarm/2026-12-25 into swarm/boulders | clean |
| 0efa50f5c | 24 23:01 | Merge origin/swarm/2026-12-25 into swarm/winter | by hand, kept: main.rs |
| bc69851d5 | 24 23:02 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/clouds | clean |
| 928185a0a | 24 23:02 | Merge origin/swarm/2026-12-25 into the sky train | clean |
| 1b007720e | 24 23:03 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| de3ad3870 | 24 23:03 | Merge origin/swarm/2026-12-25 into swarm/plant-shadows | clean |
| c0b9a65dd | 24 23:04 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/sky-four-bands | clean |
| be0e55f2d | 24 23:04 | Merge swarm base into terrain-a | clean |
| 9561b13a0 | 24 23:05 | Merge origin/swarm/2026-12-25: autumn colours sit on the traced crowns | clean |
| d7e6f1e69 | 24 23:06 | merge alpine 44cb9d7b into view-lake (alpine's joint blocks, darker walls, rock test; view-lak | by hand, kept: alpine.rs, engine.rs |
| ff1fb50f5 | 24 23:06 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake | clean |
| b60463410 | 24 23:06 | Merge origin/swarm/2026-12-25 into swarm/water-snow | clean |
| 8dfe2d8aa | 24 23:06 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/alpine | clean |
| b873cc370 | 24 23:06 | Merge origin/swarm/2026-12-25 into swarm/gi (gallery index only) | clean |
| 3fda5201e | 24 23:06 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| 994586d01 | 24 23:07 | Merge origin/swarm/2026-12-25 (conifer train) into swarm/conifer-b | clean |
| 5353ac374 | 24 23:07 | Merge swarm/aspen (2aaa59b9): one autumn for every broadleaf, clone traits move autumn.slang's | by hand, kept (app read in round 2): app.slang, engine.rs |
| 373129004 | 24 23:09 | Merge swarm/shrubs (a2d7b620) into swarm/plant-shadows | clean |
| d15f67cbb | 24 23:09 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/one-light | clean |
| c4cb73e5e | 24 23:10 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/camera | clean |
| af40886e5 | 24 23:10 | Merge the sky train s5 into swarm/perf | clean |
| 31a776ac6 | 24 23:11 | Merge swarm/shrubs (a2d7b620): autumn on the clone crowns and near leaves; rabbitbrush flowers | by hand, kept (app read in round 2): engine.rs |
| fed44060f | 24 23:11 | Merge swarm/conifer-near (b8c872e7) into swarm/plant-shadows; its twigs cast into the fine sun | by hand, kept (app read in round 2): engine.rs |
| 89bcd4cba | 24 23:12 | Merge origin/swarm/2026-12-25 into swarm/conifer-a | clean |
| 9a4456e6d | 24 23:14 | Merge origin/swarm/2026-12-25 (conifer and terrain trains) into swarm/wind | clean |
| 2f4d9511d | 24 23:14 | Merge origin/swarm/2026-12-25 into swarm/motion | clean |
| 55bab4d91 | 24 23:14 | Merge commit '61c59db3' (terrain-b: brush back below the cliffs) into swarm/slopes | clean |
| 21583bcd9 | 24 23:14 | Merge origin/swarm/scout-snowwater: pools, lips and jumps in creeks, terrain-driven snow lay | clean |
| 54e4cd239 | 24 23:14 | Merge swarm/int-perf-shrubs2 (8390e62a) into the foliage train | clean |
| 752df8b75 | 24 23:14 | Merge swarm/conifer-near (1112321f) into the foliage train | clean |
| 96c2d4102 | 24 23:14 | Merge swarm/wetland (a00b940a) into the foliage train | clean |
| ced9dd6b1 | 24 23:14 | Merge swarm/wind (bd764702) into the foliage train | clean |
| dc0e1a046 | 24 23:14 | Merge swarm/grass (560fa5f7) into the foliage train | clean |
| b5bbe9ec2 | 24 23:14 | Merge swarm/scout-crowns-near (b4e7c87e) into the foliage train | clean |
| b870d3c3e | 24 23:14 | Merge remote-tracking branch 'origin/swarm/shrubs' into swarm/view-foothills-2 | clean |
| 799071d19 | 24 23:15 | Merge swarm/alpine (be7cb9ef) into terrain train T5b | clean |
| c9e36403a | 24 23:15 | Merge swarm/terrain-a (7dd59095) into terrain train T5b | clean |
| cab665485 | 24 23:15 | Merge swarm/view-valley (39a3556c) into terrain train T5b | clean |
| 281906ff0 | 24 23:15 | Merge swarm/view-lake (85f191e0) into terrain train T5b | clean |
| 8f21784ed | 24 23:15 | Merge swarm/valley-floor (e85a33b6) into terrain train T5b | clean |
| eb8afcc15 | 24 23:15 | Merge swarm/perf into the sky train (d4c3231d) | clean |
| 01bec6732 | 24 23:15 | Merge swarm/gi into the sky train (b873cc37) | clean |
| 1d7bb8261 | 24 23:15 | Merge swarm/scout-skylight into the sky train (1643311e) | clean |
| 4c93ef904 | 24 23:15 | Merge swarm/weather into the sky train (8539b0a8) | clean |
| b80473e3c | 24 23:15 | Merge swarm/water-snow into the sky train (dc141794) | clean |
| e043e15a9 | 24 23:15 | Merge swarm/audit-core into the sky train (339f15d4) | clean |
| 94a394cc1 | 24 23:15 | trial: merge swarm/valley-floor (standing steppe) | by hand, kept: app.slang |
| 71c4ff6dd | 24 23:17 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-sky | clean |
| a7aa6195f | 24 23:17 | Merge origin/swarm/2026-12-25; aspens at true size afar, on soil below 40 degrees, under the m | by hand, kept: app.slang, engine.rs |
| a94b7f27b | 24 23:18 | Merge swarm/grass (da00eb9c) into the foliage train | clean |
| ade7cad80 | 24 23:18 | Merge swarm/conifer-a (f413031f) into the foliage train | clean |
| 1e231f45d | 24 23:18 | Merge swarm/shrubs (5c936a4a) into the foliage train | clean |
| 2ba10f0b6 | 24 23:18 | Merge swarm/valley-trees-with-aspen (8f46edb8) into the foliage train | clean |
| 874fc1082 | 24 23:18 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/grass | clean |
| 0b4e29da5 | 24 23:18 | Merge swarm/wind (9a4456e6) into the foliage train | clean |
| 6f9eed206 | 24 23:19 | Merge origin/swarm/2026-12-25 (1cdb7686) into swarm/conifer-near | clean |
| 769515314 | 24 23:19 | Merge origin/swarm/2026-12-25 into swarm/orbit | clean |
| 2903aef67 | 24 23:20 | Merge swarm/origin/swarm-branch into the sky train (origin/swarm/2026-12-25) | by hand, kept: engine.rs, gpu.rs, taau.rs, taau.slang |
| 3e10239ec | 24 23:20 | Merge swarm/conifer-near (31578f7b) into the foliage train | clean |
| 9ca842156 | 24 23:21 | Merge swarm/conifer-b (3af2b338) into the foliage train | clean |
| 6c6c304d9 | 24 23:21 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/motion | clean |
| 7d124bbb1 | 24 23:21 | Merge origin/swarm/2026-12-25 into swarm/night | by hand, kept: engine.rs |
| 14c38c889 | 24 23:22 | Merge origin/swarm/2026-12-25 into swarm/goldenhour | clean |
| f73db6f62 | 24 23:23 | Merge origin/swarm/2026-12-25 (1cdb7686, foliage F3) into terrain train T5b | by hand, kept: app.slang, engine.rs |
| 2dbabc2ea | 24 23:23 | Merge origin/swarm/2026-12-25 into swarm/scout-crowns-near | clean |
| 5f851b3d3 | 24 23:24 | merge alpine 81d2665e into view-lake | by hand, kept: alpine.rs |
| 324209388 | 24 23:24 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake (Drummond willow b | by hand, kept: engine.rs |
| daffa0e73 | 24 23:25 | Merge origin/swarm/2026-12-25 into swarm/water-snow; crisper creek foam, less chrome in pools | by hand, kept: engine.rs |
| 6d878ef1d | 24 23:25 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/light | clean |
| 3b49e1038 | 24 23:25 | Merge origin/swarm/2026-12-25 (foliage train) into swarm/plant-shadows | FAULT, deletes shrubs/tests/handover.rs; by hand, in part: app.slang, engine.rs |
| 29ad5b23e | 24 23:26 | Merge origin/swarm/2026-12-25 into swarm/slopes | by hand, kept: app.slang |
| 9d9d53ac0 | 24 23:26 | Merge origin/swarm/2026-12-25 (foliage F3): the shared near leaf outline replaces mine | clean |
| 40c8a450f | 24 23:26 | Merge origin/swarm/2026-12-25 (0b4e29da, foliage F4) into terrain train T5b | clean |
| 43c07f4fc | 24 23:26 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/flowers | clean |
| 344eba75c | 24 23:26 | Merge origin/swarm/2026-12-25 into swarm/valley-floor | by hand, kept: app.slang |
| edf4f6e30 | 24 23:33 | Merge swarm/scout-understory (2e723893): needle litter wins over the shrub field under conifer | by hand, kept: app.slang, conifer-near.path.toml, engine.rs, litter.rs |
| a97b8d21c | 24 23:33 | Merge origin/swarm/2026-12-25 into swarm/plant-shadows | clean |
| 154629368 | 24 23:33 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| 943c8603f | 24 23:34 | Merge origin/swarm/2026-12-25 into swarm/deadwood | by hand, kept: main.rs |
| b55111308 | 24 23:35 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| 29478eafe | 24 23:35 | Merge origin/swarm/2026-12-25 (0b4e29da) into swarm/camera | clean |
| fad7381ae | 24 23:35 | Merge swarm/s5 into the sky train (train-sky-s5) | by hand, kept: engine.rs |
| 629f50719 | 24 23:35 | Merge swarm/audit-sky into the sky train (1b83ea0b) | clean |
| eec20a080 | 24 23:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wind | clean |
| 26dab8cc8 | 24 23:36 | Merge swarm/valley-floor (d40e48e1) into terrain train T6 | clean |
| 0d65903b8 | 24 23:36 | Merge swarm/terrain-a (f7794cd5) into terrain train T6 | clean |
| 197681061 | 24 23:36 | Merge swarm/boulders (83779b4f) into terrain train T6: three storeys of blocks, none on crests | clean |
| a8bf91e42 | 24 23:37 | Merge origin/swarm/2026-12-25 into swarm/valley-trees-with-aspen | clean |
| 4af3eb0bf | 24 23:37 | Merge swarm/winter-treemap (c752301b) into the foliage train | clean |
| a73399313 | 24 23:37 | Merge swarm/scout-crowns-near (2dbabc2e) into the foliage train | clean |
| 5f884f68c | 24 23:37 | Merge swarm/audit-continuity (72d3a640) into the foliage train | by hand, kept: app.slang |
| c99526b03 | 24 23:38 | Merge origin/swarm/2026-12-25 (40c8a450, terrain T5b) into the foliage train | clean |
| e72d15709 | 24 23:38 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| bbaeb1a02 | 24 23:38 | Merge origin/swarm/2026-12-25 (40c8a450) into swarm/one-light | by hand, kept: app.slang, build.rs, engine.rs, taau.rs, taau.slang |
| 05907c91e | 24 23:39 | Merge origin/swarm/2026-12-25 (40c8a450, terrain T5) into swarm/camera | clean |
| 362d8dd10 | 24 23:39 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/night | clean |
| 2c3b06b7f | 24 23:40 | Merge origin/swarm/2026-12-25 (40c8a450) into swarm/conifer-b | clean |
| ee25efabc | 24 23:41 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/sky-four-bands | clean |
| 95e75fdfc | 24 23:41 | Merge origin/swarm/2026-12-25 into swarm/clouds | clean |
| 6a27236f5 | 24 23:41 | Merge origin/swarm/clouds (cb32ec81) into swarm/clouds-b2: first lane's method is the before i | clean |
| 0e00dc748 | 24 23:42 | Merge origin/swarm/2026-12-25: autumn on the shared wind field and the merged shrubs and aspen | by hand, kept (app read in round 2): engine.rs |
| 518f6ec46 | 24 23:43 | Merge origin/swarm/2026-12-25 into swarm/alpine; alpine: grids of all anchors share one planet | by hand, kept: alpine.rs, engine.rs |
| 7f36c81b3 | 24 23:44 | Merge swarm/int-perf-grid (e37bf808) into terrain train T6 | clean |
| 29041e098 | 24 23:44 | Merge swarm/flowers (43c07f4f) into the foliage train | clean |
| a020695c5 | 24 23:44 | Merge swarm/valley-trees (9aa8fb7c) into the foliage train | clean |
| 96d31b456 | 24 23:44 | Merge swarm/view-lake (32420938) into terrain train T6: no conifers in the lakes, mountain wil | by hand, kept: engine.rs |
| b898b9676 | 24 23:44 | Merge remote-tracking branch 'origin/swarm/valley-floor' into swarm/cost-steppe | clean |
| 12c3fa7c7 | 24 23:45 | Merge sky train s5 into cost-clouds-march (perf's cloud skips are the base; docs joined) | clean |
| a9af3d1bc | 24 23:46 | Merge origin/swarm/2026-12-25 (40c8a450, foliage F4 and terrain T5b) into swarm/grass | clean |
| b6ccd35dd | 24 23:46 | Merge remote-tracking branch 'origin/swarm/flowers' into swarm/cost-grass-canopy | clean |
| bdc4d46da | 24 23:46 | Merge origin/swarm/water-snow into cost-water (base for water savings) | by hand, kept: engine.rs |
| 6b264fe79 | 24 23:46 | Merge commit '339f15d45' into swarm/audit-season | clean |
| ac75291ba | 24 23:46 | Merge origin/swarm/gi (b873cc37) as the base for cost work on lighting | by hand, kept: engine.rs |
| 07113ae38 | 24 23:46 | Merge swarm/weather (0602126f) into the sky train | clean |
| 64866dc2e | 24 23:46 | Merge train-sky-s5 (e72d1570, on 40c8a450) into the S6 base | clean |
| d07bb6224 | 24 23:46 | Merge train-sky-s5 (e72d1570, on 40c8a450) into the sky train S6 | clean |
| c00ae4bc8 | 24 23:46 | Merge origin/swarm/2026-12-25 (40c8a450) into view-valley 10aeae13 | by hand, kept: app.slang, build.rs, glue.rs, lib.rs |
| d22d0d7af | 24 23:46 | Merge swarm/orbit (8e519d76) onto the S6 sky train | clean |
| f7d1cb6cf | 24 23:46 | Merge swarm/motion (c914132a) onto the S6 sky train: logs, picture and bench tools only | clean |
| 9149729bc | 24 23:47 | Merge origin/swarm/slopes (36324150) into swarm/cost-slope-cover | clean |
| d7b135f25 | 24 23:47 | Merge remote-tracking branch 'origin/swarm/flowers' into swarm/fast-flowers | clean |
| 0e24b5903 | 24 23:48 | Merge origin/swarm/2026-12-25 (40c8a450) | clean |
| b2c808660 | 24 23:48 | Merge swarm/camera (c4cb73e5) onto the S6 sky train | by hand, kept: engine.rs |
| 6df16be1b | 24 23:48 | Merge origin/swarm/2026-12-25 into swarm/winter | by hand, kept: app.slang, engine.rs |
| b911bd3c6 | 24 23:49 | Merge remote-tracking branch 'origin/swarm/boulders' into swarm/cost-boulders | clean |
| a55984b94 | 24 23:49 | Merge swarm/night (7d124bbb) into the sky train | by hand, kept: engine.rs, lut.slang, sun_vis.slang |
| d6e7bc833 | 24 23:49 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| 1e2b7bcb8 | 24 23:50 | Merge origin/swarm/2026-12-25 (e72d1570, sky) into terrain train T6 | clean |
| a818f2264 | 24 23:50 | Merge swarm/motion into the sky train (c914132a) | clean |
| ce46376ea | 24 23:50 | Merge branch 'swarm/mh-5-weather' into swarm/mh-5-night | clean |
| 8d128b10d | 24 23:51 | Merge swarm/weather into the sky train (3220099b) | clean |
| cfa464f06 | 24 23:51 | Merge swarm/orbit into the sky train (8e519d76) | clean |
| 58678de5b | 24 23:51 | Merge swarm/mh-6-camera (camera c4cb73e5) onto S6 with weather and night (swarm/mh-5-night) | by hand, kept: engine.rs, main.rs |
| 3985988ec | 24 23:51 | Merge swarm/water-snow into the sky train (cb31ab3e) | by hand, kept: engine.rs |
| c8c0e3fa3 | 24 23:51 | Merge swarm/water-snow (cb31ab3e) into the sky train | by hand, kept: engine.rs |
| d3962da89 | 24 23:51 | Merge origin/swarm/2026-12-25 (e72d1570, sky S5) into the foliage train | clean |
| a2a2ae24a | 24 23:51 | Merge water-snow cb31ab3e onto weather and night | clean |
| 62cf4ab0b | 24 23:51 | Merge origin/swarm/2026-12-25 (e72d1570, sky train S5) into view-valley 10aeae13 | clean |
| 2377c28cc | 24 23:51 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/light | clean |
| 0c9b33a7f | 24 23:52 | Merge remote-tracking branch 'origin/swarm/mh-5-night' into swarm/hour-2130 | clean |
| 9af62f19c | 24 23:52 | Merge train-sky-s6 (3985988e) into swarm/mh-5-night | clean |
| 558bfc67f | 24 23:52 | Merge origin/swarm/2026-12-25 into swarm/water-snow; logs and pictures of handover 4 | by hand, kept: engine.rs, lakes.slang, pass.rs |
| da658e2ae | 24 23:53 | Merge origin/swarm/2026-12-25 into swarm/water-snow | clean |
| 89f1ad0eb | 24 23:53 | Merge swarm/plant-shadows (d65281b1, approved) into swarm/water-snow | by hand, kept: app.slang |
| 45501e65f | 24 23:53 | Merge swarm/view-foothills-2 (da26e071) into the foliage train | clean |
| 8d621a94a | 24 23:53 | Merge origin/swarm/2026-12-25 (e72d1570, sky train S5) into slopes 36324150 | clean |
| 12d00a26a | 24 23:54 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/valley-floor | clean |
| 012992436 | 24 23:54 | Merge swarm/plant-shadows (d65281b1) into the foliage train | by hand, kept: app.slang |
| 183b33f0a | 24 23:54 | Merge origin/swarm/night into swarm/hour-2045 (test base: the setting sun by height) | by hand, kept: sun_vis.slang |
| 81be9d584 | 24 23:54 | Merge swarm/water-snow (558bfc67: pictures and logs, same code as cb31ab3e) | clean |
| 513aa1338 | 24 23:55 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/hour-0630 | clean |
| cf8f723c7 | 24 23:55 | Merge swarm/autumn (0e00dc74) into the foliage train | by hand, kept: engine.rs, glue.rs |
| 196833578 | 24 23:55 | Merge origin/swarm/2026-12-25 into swarm/boulders | clean |
| e18f7bfac | 24 23:56 | Merge swarm/view-ridge-2 (a78e0b1b) into terrain train T7: conifers on barren rock have a crow | clean |
| ac78b60b2 | 24 23:57 | Merge swarm/mh-5-night (81be9d58: S6 3985988e + night) into swarm/mh-6-camera-night | clean |
| 47947d29c | 24 23:57 | Merge swarm/camera (bb9d61c8: the new camera is opt-in) into swarm/mh-6-camera-night | by hand, kept: main.rs |
| 3f17adfc7 | 24 23:57 | Merge origin/swarm/2026-12-25 (e72d1570, sky train) into swarm/one-light | by hand, kept: engine.rs, taau.rs, taau.slang |
| 0fa07a8f5 | 24 23:58 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/fast-twice | clean |
| 7f48062ac | 24 23:58 | Merge origin/swarm/2026-12-25 (e72d1570) into swarm/plant-shadows | by hand, kept: app.slang |
| cf49115a9 | 24 23:59 | Merge swarm/mh-3-view-valley (62cf4ab0b, view-valley 10aeae13) into terrain train T7: no black | clean |
| 76752a594 | 24 23:59 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/fast-cloud-recon | clean |
| 0b907fc7a | 24 23:59 | Merge train-sky-s6 (e69eec63) into swarm/mh-5-night | clean |
| dd85abaa1 | 24 23:59 | Merge remote-tracking branch 'origin/swarm/mh-5-weather' into swarm/weather | clean |
| e4020c20a | 25 00:00 | Merge remote-tracking branch 'origin/swarm/clouds' into swarm/fast-cloud-recon | by hand, kept: clouds_common.slang |
| b141fdd94 | 25 00:01 | Merge remote-tracking branch 'origin/swarm/grass' into swarm/cost-grass-draw | clean |
| 2f6ef4326 | 25 00:03 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-season | clean |
| bced9fcda | 25 00:03 | Merge origin/swarm/water-snow into cost-water | clean |
| 4ef1e07e1 | 25 00:04 | Merge origin/swarm/conifer-near (f2ca28be) into swarm/cost-shoots | clean |
| e1c44c5d2 | 25 00:05 | Merge origin/swarm/2026-12-25 into swarm/neural | by hand, kept: capture.rs, engine.rs |
| 88c368210 | 25 00:05 | Merge train-sky-s6 (e69eec63) into swarm/mh-6-camera | clean |
| c796f53f5 | 25 00:06 | Merge swarm/camera (bb9d61c8: the new camera is opt-in) into swarm/mh-6-camera, without night | clean |
| 3b823e3cb | 25 00:06 | Merge branch 'swarm/grass' into swarm/cost-grass-canopy-wip | clean |
| 554a77c30 | 25 00:07 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/sky-four-bands | clean |
| 1504e5533 | 25 00:08 | Merge origin/swarm/2026-12-25 (T6) into swarm/agree-rock | clean |
| a021c38b4 | 25 00:08 | Merge swarm/grass (f63899a7) with the swarm tip 1e2b7bcb8 | clean |
| 137f5d7e8 | 25 00:08 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/one-light | clean |
| cf82d9fca | 25 00:09 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| c2c4ecb33 | 25 00:09 | Merge swarm/audit-materials (148b2f59) into the sky train | clean |
| f3015e926 | 25 00:09 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-flowers | clean |
| 2cb285416 | 25 00:09 | Merge origin/swarm/2026-12-25 (1e2b7bcb, terrain T6) into the foliage train | clean |
| f7fe08341 | 25 00:09 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/season-spring | clean |
| 16e7689a5 | 25 00:10 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/cost-cpu-spikes | by hand, kept: engine.rs |
| 95f9752ec | 25 00:10 | Merge swarm/slopes (c5e774e7) into swarm/mh-3-slopes | clean |
| bf5ad462a | 25 00:11 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-atmosphere | clean |
| fc60b1852 | 25 00:11 | Merge origin/swarm/2026-12-25 (1e2b7bcb) into swarm/cost-broadleaf | clean |
| 5886ac8d4 | 25 00:11 | Merge origin/swarm/2026-12-25 (1e2b7bcb, terrain train T6) into slopes c5e774e7 with optics-ro | clean |
| 48586c848 | 25 00:11 | Merge train-sky-s6 (cf82d9fc, tip 1e2b7bcb) into swarm/mh-5-night | clean |
| c0a9ed891 | 25 00:12 | Merge origin/swarm/2026-12-25 (1e2b7bcb) into swarm/fast-post | by hand, kept: engine.rs, gpu.rs, optics.slang |
| a5ebdcdda | 25 00:12 | Merge swarm/audit-sky-orbit (b30d62b9) onto S6 with night | clean |
| c8ce61eb8 | 25 00:12 | Merge swarm/mh-6-camera-night (camera bb9d61c8, opt-in) onto S6 with night, audit-sky-orbit an | clean |
| 05d6d5b38 | 25 00:12 | Merge origin/swarm/2026-12-25 (1e2b7bcb) into swarm/motion | clean |
| d15c7305b | 25 00:13 | Merge swarm/view-ridge-2 (a78e0b1b) into terrain train T8 | clean |
| 721e330ee | 25 00:13 | Merge swarm/valley-floor (06ffbcb6) into terrain train T8 | clean |
| 7461c5299 | 25 00:13 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/hold-gates | clean |
| fd71b706d | 25 00:13 | Merge swarm/audit-materials (148b2f59) into terrain train T8 | clean |
| 933bcbefb | 25 00:13 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/fast-pages | clean |
| 2560e98e5 | 25 00:14 | Merge origin/swarm/2026-12-25 (1e2b7bcb8) | clean |
| 8b82fa204 | 25 00:14 | Merge origin/swarm/2026-12-25 into swarm/winter; bare oak shoots 8 to 34 cm, more of them | clean |
| df824770c | 25 00:14 | Merge origin/swarm/2026-12-25 into swarm/audit-app | clean |
| 50e6aa2eb | 25 00:14 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/valley-floor | clean |
| 8d0c06348 | 25 00:14 | Merge the pushed foliage train (e08097b9: terrain T6, flowers out) into the next one | clean |
| ab230091b | 25 00:14 | Merge swarm/valley-trees (35f0d806) into the foliage train | clean |
| 5931f741b | 25 00:15 | Merge origin/swarm/2026-12-25 (terrain T6) into swarm/alpine; alpine: ice direction from the v | by hand, kept: alpine.rs, app.slang, engine.rs, main.rs |
| ded96f480 | 25 00:15 | Merge origin/swarm/2026-12-25 (1e2b7bcb) into season-spring 2de936dd | clean |
| 781ce57d9 | 25 00:15 | Merge swarm/mh6 into the sky train (47947d29) | clean |
| 7a3f25993 | 25 00:15 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/hour-1600 | clean |
| 9c9f8d035 | 25 00:16 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-sky | by hand, kept: clouds_common.slang |
| 8425fabb8 | 25 00:16 | Merge origin/swarm/2026-12-25 into swarm/air-distance | clean |
| c93d320ef | 25 00:16 | Merge origin/swarm/2026-12-25 (1e2b7bcb, terrain train T6) into swarm/cost-lighting | clean |
| 754026d70 | 25 00:16 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-celestial | clean |
| ea676e420 | 25 00:16 | Merge origin/swarm/2026-12-25 (1e2b7bcb, terrain T6) into swarm/cost-vram | by hand, kept: memory.rs, swarm_pose.sh |
| 917b5240f | 25 00:16 | Merge swarm/grass (f63899a7) into the foliage train | clean |
| 26b33b5f6 | 25 00:16 | Merge origin/swarm/2026-12-25 (1e2b7bcb, sky S5 and terrain T6) into swarm/grass | clean |
| 0b12f7c36 | 25 00:17 | Merge swarm/audit-flowers (abcccebf) into bundle-plants | clean |
| 3f8c16988 | 25 00:17 | Merge swarm/wind (ee437d42) into bundle-plants | clean |
| 91fd7df1d | 25 00:17 | Merge grass f63899a7 (ready merge on 1e2b7bcb) into bundle-plants | clean |
| b6ed739c8 | 25 00:17 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-snow | clean |
| 788068eb8 | 25 00:17 | Merge view-ridge-2 a78e0b1b into bundle-conifers (on foliage train F7 e08097b9) | clean |
| 2047b9c7a | 25 00:17 | Merge swarm/audit-snow (3f458e27) into bundle-water | clean |
| f92bd2a01 | 25 00:17 | Merge swarm/water-snow (558bfc67) into bundle-water | clean |
| adac6cb79 | 25 00:17 | Merge swarm/night (97134904) into bundle-sky | clean |
| 8d86f687c | 25 00:17 | Merge swarm/audit-sky-orbit (b30d62b9) into bundle-sky | clean |
| 600f3ca6e | 25 00:18 | Merge swarm/season-spring (ded96f480) into bundle-sky | by hand, kept: main.rs |
| 67894391e | 25 00:18 | Merge swarm/light (515da9b2) into bundle-sky | clean |
| c39c74faa | 25 00:18 | Merge swarm/wetland (27ff44d9, without rivers by default) into bundle-water | by hand, kept: engine.rs |
| 1a6f4da74 | 25 00:18 | Merge swarm/agree-rock (0357bed7) into the rock bundle: rock keeps its measured brightness nea | clean |
| 51c05b8ef | 25 00:18 | Merge cost-lighting 07388d61 (lighting.local without arc trigonometry) as the base for the hal | clean |
| 6010cdf26 | 25 00:18 | Merge swarm/audit-flightcam (60351cdf) into bundle-audits | clean |
| 68d2a2609 | 25 00:18 | Merge swarm/hour-1600 (7a3f2599) into bundle-audits | clean |
| 8bfb9beb3 | 25 00:18 | Merge swarm/hold-gates (7461c529) into bundle-audits | clean |
| cccc2f956 | 25 00:18 | Merge swarm/scout-riparian (31612545) into bundle-audits | clean |
| fcdcfc651 | 25 00:18 | Merge swarm/audit-celestial (44878949) into bundle-audits | clean |
| 1242d2605 | 25 00:18 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-worldstate | clean |
| 6a32be558 | 25 00:18 | Merge commit 'cf82d9fc' into train-sky-s7 | clean |
| 872b6f49e | 25 00:18 | Merge swarm/audit-data (73acbb00) into bundle-audits | clean |
| 9dd2f18b2 | 25 00:18 | Merge swarm/fast-post (54d4d0e8) into bundle-audits | by hand, kept: engine.rs, gpu.rs, optics.slang |
| c61111a65 | 25 00:18 | Merge train-sky-s7 (6a32be55) into bundle-sky | clean |
| 032fba41a | 25 00:18 | Merge origin/swarm/2026-12-25 (1e2b7bcb) into swarm/fast-sky | clean |
| 8b48d14ab | 25 00:19 | Merge origin/swarm/2026-12-25 into swarm/view-olympus-2 | clean |
| 6d5471657 | 25 00:19 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| aa692049e | 25 00:19 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-flowers | clean |
| 7afe1c3d2 | 25 00:19 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/gi-b2 | clean |
| 2f7353734 | 25 00:19 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/season-spring | clean |
| e943a0e4e | 25 00:19 | Merge origin/swarm/2026-12-25 into swarm/fast-celestial | clean |
| 05fe2ee7e | 25 00:19 | Merge swarm/clouds (94df50ff) into bundle-sky | by hand, kept: clouds_common.slang |
| d00aeaa5a | 25 00:19 | Merge origin/swarm/air-distance (ADR 0301) into swarm/season-spring: the month sets the haze c | by hand, kept: engine.rs |
| c7e80a177 | 25 00:20 | Merge origin/swarm/2026-12-25 (e08097b9, foliage F7) into terrain train T8 | clean |
| e7debdbe7 | 25 00:22 | Merge remote-tracking branch 'origin/swarm/bundle-sky' into swarm/fu-clouds | clean |
| e3694ea21 | 25 00:22 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-season | clean |
| 84f9d1473 | 25 00:22 | Merge origin/swarm/2026-12-25 (e08097b9, foliage train F8) into the rock bundle | clean |
| e96427e7d | 25 00:22 | Trial merge of c39c74faa (reviewer-5: git and slangc only, not built) | clean |
| 2208031ed | 25 00:22 | Trial merge of 9a9529438 (reviewer-5: git and slangc only, not built) | clean |
| 965f5f77b | 25 00:22 | Trial merge of 84f9d1473 (reviewer-5: git and slangc only, not built) | clean |
| 97d82a64d | 25 00:22 | Trial merge of 0b12f7c36 (reviewer-5: git and slangc only, not built) | clean |
| d2e196a38 | 25 00:22 | Trial merge of 872b6f49e (reviewer-5: git and slangc only, not built) | by hand, kept: engine.rs |
| 01e352a0c | 25 00:23 | Merge swarm/wind (ee437d42) into the foliage train | clean |
| b08207203 | 25 00:23 | Merge swarm/audit-flowers (f3015e92) into the foliage train | clean |
| d6f63bf90 | 25 00:23 | Merge swarm/grass (119ce349) into the foliage train | clean |
| 17c36d422 | 25 00:23 | Merge swarm/deadwood (f66f4ee5) into the foliage train | by hand, kept: main.rs |
| c1d05cd54 | 25 00:23 | Merge swarm/air-distance into swarm/air-sum | clean |
| 629bfc96e | 25 00:23 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/air-cloudshadow | clean |
| 480ee1239 | 25 00:23 | Merge swarm/air-smoke into swarm/air-sum | by hand, kept: params.rs |
| b508e69d8 | 25 00:23 | Merge swarm/air-dust into swarm/air-sum | by hand, kept: params.rs |
| be10bc1dd | 25 00:23 | Merge origin/swarm/aspen (2560e98e5) into swarm/block-aspen | clean |
| a5984d669 | 25 00:23 | Merge swarm/air-rays into swarm/air-sum | by hand, kept: lib.rs |
| 4ba8825c6 | 25 00:23 | Merge swarm/train-sky-s6 (cf82d9fc, looked at: PASS) into swarm/air-sum | by hand, kept: engine.rs |
| 48f3e8d0d | 25 00:24 | Merge swarm/audit-sky-weather (e015da66) into bundle-sky-2 | clean |
| 967644bf4 | 25 00:24 | Merge swarm/air-cloudshadow into swarm/air-sum | by hand, kept: engine.rs |
| 173ac3d32 | 25 00:24 | Merge origin/swarm/train-sky-s6 into swarm/gi: local light on again, now that blade edges are  | by hand, kept: engine.rs |
| 85baf4f5d | 25 00:24 | Merge remote-tracking branch 'origin/swarm/alpine' into swarm/block-alpine | clean |
| f5f1d4bf8 | 25 00:24 | Merge swarm/one-light (9f67eb88) into bundle-sky-2 | by hand, kept: app.slang, build.rs, lakes.slang, pass.rs |
| e892d8f8e | 25 00:24 | Merge origin/swarm/clouds (94df50ff) into cost-clouds-march: clear ball for the new cumulus fi | by hand, kept: cloud_field.slang, clouds_common.slang, clouds_frame.slang, cover_slope.rs, march.slang, pass.rs |
| 787027f6f | 25 00:24 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/fast-terrain-draw | clean |
| 0047aeacc | 25 00:24 | Merge swarm/air-inversion into swarm/air-sum | by hand, kept: continuity.rs, day.rs |
| 60966ca5b | 25 00:24 | Merge swarm/air-wet into swarm/air-sum | clean |
| 87186d23c | 25 00:24 | Trial merge of f3015e92 (reviewer-5: git and slangc only, not built) | clean |
| acbaef0c8 | 25 00:24 | Trial merge of 119ce349 (reviewer-5: git and slangc only, not built) | clean |
| ffde84fc3 | 25 00:24 | Trial merge of f66f4ee5 (reviewer-5: git and slangc only, not built) | by hand, kept: main.rs |
| a81ea95be | 25 00:24 | Merge origin/swarm/cost-broadleaf (912b894fd) into swarm/block-aspen: far aspens without a tru | clean |
| f77013799 | 25 00:24 | Merge swarm/weather into block-floorgrid | clean |
| e15bf4f61 | 25 00:25 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/fast-upload | clean |
| f82b24f88 | 25 00:25 | Merge origin/swarm/2026-12-25 (1e2b7bcb) into swarm/fast-sunmaps | clean |
| d2afa7d40 | 25 00:25 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/fast-materials | clean |
| c763db4c3 | 25 00:25 | Merge swarm/air-dust into swarm/air-sum (day of dust, ADR 0302) | clean |
| 5ffeac904 | 25 00:25 | Merge swarm/goldenhour (4631d1d4) onto the swarm tip e08097b9 | clean |
| 7e4aab55d | 25 00:25 | Merge swarm/air-rays into swarm/air-sum (README) | clean |
| ee00aecda | 25 00:26 | Merge origin/swarm/2026-12-25 (e08097b9) into swarm/fast-cull; depth.hiz moves to binding 20 i | by hand, kept: lib.rs |
| 182f5ff6f | 25 00:26 | Trial merge of a435f536 (reviewer-5: git and slangc only, not built) | clean |
| 335256f75 | 25 00:26 | Trial merge of e015da66 (reviewer-5: git and slangc only, not built) | clean |
| 518f6e6ed | 25 00:26 | Trial merge of cf377fe2 (reviewer-5: git and slangc only, not built) | clean |
| 773fea94b | 25 00:26 | Trial merge of 883624ed (reviewer-5: git and slangc only, not built) | clean |
| e4773df71 | 25 00:27 | Merge origin/swarm/2026-12-25 (e08097b99) into swarm/raytrace | clean |
| abd4f3fe0 | 25 00:27 | Merge swarm/air-smoke into swarm/air-sum (app switch, ADR 0304, wider forward cut) | by hand, kept: engine.rs, lut.slang, model.rs |
| f2446f239 | 25 00:27 | Merge swarm/clouds into the sky train (94df50ff) | by hand, kept: clouds_common.slang |
| d637e8457 | 25 00:27 | Merge swarm/valley-floor (a435f536) into terrain train T8: no flat bands, measured sagebrush h | clean |
| eafc90ce8 | 25 00:28 | Merge swarm/train-sky-s6 (cf82d9fc, passed) into terrain train T8 | clean |
| b5902565c | 25 00:28 | Merge swarm/audit-snow (cf377fe2: test and lint fixes) into bundle-water | clean |
| 1ffc71105 | 25 00:28 | Merge swarm/goldenhour (edb15981: logs, README and ADR) | clean |
| 339e4d261 | 25 00:28 | Merge bundle-plants 0b12f7c3 (grass, wind, audit-flowers) into bundle-green | clean |
| 92a5787c8 | 25 00:28 | Merge audit-flowers aa692049 (with the tip) into bundle-green | clean |
| c17c07c3b | 25 00:29 | Merge aspen 883624ed into bundle-green (last, comes out alone) | clean |
| a881a1938 | 25 00:29 | Merge swarm/bundle-water (b5902565) onto bundle-audits (9dd2f18b) | by hand, kept: engine.rs |
| 4b34c39ab | 25 00:29 | Merge origin/swarm/2026-12-25 into swarm/hour-2130 | clean |
| 28ff9e228 | 25 00:29 | Merge origin/swarm/2026-12-25 into swarm/season-autumn | clean |
| 4af7986ec | 25 00:29 | Merge bundle-rock (eee74d75) into bundle-fixes: rock brightness and edges, alpine island speci | clean |
| 5394e5b6c | 25 00:29 | Merge bundle-water (c39c74fa) into bundle-fixes: water-snow, audit-snow, wetland | by hand, kept: engine.rs |
| 51cbd9394 | 25 00:29 | Merge swarm/audit-snow (cf377fe2) into bundle-fixes | clean |
| 3ef5af0dc | 25 00:30 | Merge remote-tracking branch 'origin/swarm/train-sky-s6' into swarm/air-smoke | FAULT in extra_aerosol.rs, rest kept: extra_aerosol.rs, lut.slang, model.rs |
| 6434f311b | 25 00:30 | Merge origin/swarm/2026-12-25 (e08097b99) into swarm/winter: bare crowns from the bent twig pi | by hand, kept: app.slang |
| c6a7c731c | 25 00:30 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/gi | clean |
| 3b96250ab | 25 00:30 | Merge remote-tracking branch 'origin/swarm/air-sum' into swarm/air-smoke | clean |
| 5d2947384 | 25 00:31 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/fast-terrain-draw | clean |
| 2ea303ea5 | 25 00:31 | Merge origin/swarm/2026-12-25 (6d547165, sky train S6) into swarm/back-sky | clean |
| 8b72c2b97 | 25 00:31 | Merge swarm/air-dust into swarm/air-sum (motes) | clean |
| ab5135757 | 25 00:31 | Merge swarm/goldenhour (35e9d6c5: before and after pictures) | clean |
| 521029e00 | 25 00:32 | Merge origin/swarm/2026-12-25 (6d547165, sky S6) into terrain train T8 | clean |
| cc8bc5df1 | 25 00:32 | Merge swarm/air-smoke (shared aerosol slot, wider forward cut) into swarm/air-dust | by hand, kept: extra_aerosol.rs, model.rs, params.rs |
| 8dc10eb40 | 25 00:33 | Merge swarm/int-perf-dive: no sub-pixel grass tufts on the Dive | clean |
| 739fcc4b0 | 25 00:33 | Merge swarm/air-sum (all air lanes, sky train S6) into swarm/air-dust | clean |
| 504ac6049 | 25 00:33 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/haze-b2 | clean |
| d9c05282a | 25 00:34 | Merge origin/swarm/2026-12-25 (6d547165, sky S7) into the foliage train | by hand, kept: app.slang, engine.rs |
| 76bc3b3cd | 25 00:34 | Merge origin/swarm/air-distance and origin/swarm/2026-12-25 into swarm/haze-b2; layer's free a | by hand, in part: haze_run.sh, haze.sh, mixed_layer.rs, params.rs |
| 93954f160 | 25 00:34 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/fast-twice | clean |
| 1b2b4da9f | 25 00:34 | Merge bundle-sky-2 (f5f1d4bf) onto bundle-green-2 (c17c07c3) | clean |
| 91e76d10a | 25 00:34 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/hour-0800 | clean |
| c04dc33b0 | 25 00:34 | Merge swarm/int-perf-conifer: the stand skips pixels whose weight in the resolve is 0 | clean |
| 11ee62353 | 25 00:34 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/hour-1300 | clean |
| 6acacfe1f | 25 00:35 | Merge origin/swarm/mh-3-slopes (5886ac8d) into cost-slope-cover | clean |
| 594ee1e0c | 25 00:35 | Merge origin/swarm/2026-12-25 (6d547165) into cost-slope-cover | clean |
| 4a6bde313 | 25 00:36 | Merge the swarm tip 6d547165 (sky S6) into bundle-green | clean |
| 4799e0e4d | 25 00:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-ocean | clean |
| 67c6cbc51 | 25 00:36 | Merge commit '7a05f14dd' into train-clouds | by hand, kept: clouds_common.slang, shear.rs |
| d407c9e40 | 25 00:36 | Merge origin/swarm/2026-12-25 into swarm/shade-truth | clean |
| dbb208416 | 25 00:37 | Merge origin/swarm/2026-12-25 into swarm/weather | clean |
| a6162ce5b | 25 00:37 | Merge origin/swarm/2026-12-25 (521029e0) into fast-counters | by hand, kept: lib.rs |
| 844afcc45 | 25 00:37 | Merge swarm/bundle-sky-b (48f3e8d0) into mx-goldenhour, onto the tip 521029e0 | clean |
| d3b000961 | 25 00:37 | Merge swarm/view-olympus-2 (a43c58e1) into terrain train T9: brush on the lower ribs of Olympu | clean |
| 4b449b9e5 | 25 00:38 | Merge swarm/goldenhour (35e9d6c5) into mx-goldenhour | by hand, kept: engine.rs |
| 5bb0785ae | 25 00:38 | Merge origin/swarm/2026-12-25 (521029e0) into swarm/fast-start; the first conifer map starts b | by hand, kept: engine.rs, main.rs |
| 97a66f597 | 25 00:38 | Merge swarm/back-sky (8845e0b0) into mx-goldenhour: shafts read cloud textures by their own si | clean |
| afaef4725 | 25 00:38 | Merge swarm/bundle-fixes (51cbd9394) onto the tip 521029e0 (T8) | by hand, kept: alpine.rs |
| dbbdeb4cb | 25 00:39 | Merge origin/swarm/2026-12-25 (521029e0: gi, view-valley, terrain T8) into swarm/cost-resolve | by hand, kept: app.slang |
| 369ae74a8 | 25 00:39 | Merge origin/swarm/2026-12-25 into swarm/fast-celestial | clean |
| 1786cc1ee | 25 00:39 | Merge origin/swarm/2026-12-25 into swarm/clouds; far cirrus test at cover 0.35, log q6 | stray .rej file, rest kept: cirrus_ab.sh, cirrus.sh, clouds_common.slang, clouds_common.slang.rej, shear.rs |
| 0ca98c0db | 25 00:39 | Merge origin/swarm/2026-12-25 into swarm/audit-atmosphere | clean |
| 5bf9e61bc | 25 00:39 | Merge the swarm tip 521029e0 (terrain T8) into bundle-green | by hand, kept: alpine.rs |
| 11b8e06d2 | 25 00:39 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/hour-0530 | clean |
| 44892c1a1 | 25 00:39 | Merge swarm/night (3cee8890) into bundle-sky-b | clean |
| 594c2c5b3 | 25 00:39 | Merge origin/swarm/2026-12-25 (521029e0) into cost-clouds-march | by hand, kept: clouds_common.slang |
| bb750049d | 25 00:40 | Merge foliage train F8 (d9c05282, with the tip S6) onto T8 and bundle-fixes | brings in the deletion of the three handover files; by hand, kept: alpine.rs, engine.rs |
| ca699fcfd | 25 00:40 | Merge origin/swarm/clouds (1786cc1ee) into swarm/clouds-b2; flatter condensation level | by hand, kept: clouds_common.slang, thermals.rs |
| 82a175179 | 25 00:40 | Merge foliage train F9 (02f81ca4: grass heads, deadwood, audit-flowers, wind) onto T8, bundle- | clean |
| aa4ceaa9a | 25 00:40 | Merge remote-tracking branch 'origin/swarm/clouds' into swarm/clouds-b3 | clean |
| 2e4d3a272 | 25 00:40 | Merge origin/swarm/mh-5-night into swarm/sky-four-bands | by hand, kept: air.slang, atmosphere_frame.slang, lut_pass.rs, lut.slang, model.rs, sky.slang, twilight_table.rs |
| f51cef72d | 25 00:40 | Merge origin/swarm/2026-12-25 into swarm/fast-snow | clean |
| 65e6da6a0 | 25 00:40 | Merge swarm/air-cloudshadow into swarm/air-sum (switch, ADR 0306) | clean |
| 73f01787c | 25 00:41 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-sky | clean |
| d4f82019d | 25 00:41 | Merge origin/swarm/2026-12-25 into swarm/season-spring | clean |
| 60ccad77e | 25 00:41 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-season | clean |
| 6ae5ebe6f | 25 00:41 | Merge bundle-green-3 (5bf9e61b: conifers, plants, aspen) onto T8, bundle-fixes, F8 and F9 | clean |
| 4e8647b5d | 25 00:42 | Merge origin/swarm/2026-12-25 into swarm/cost-steppe: the march and the skips on valley-floor' | clean |
| 540517cde | 25 00:42 | Merge branch 'swarm/clouds' into swarm/fu-clouds | by hand, kept: clouds_common.slang |
| a2f3c67a3 | 25 00:42 | Merge bundle-sky-b (44892c1a) onto T8 and bundle-fixes | by hand, kept: optics.slang, pass.rs |
| 8cdb3c653 | 25 00:43 | Merge origin/swarm/2026-12-25 into swarm/fast-post | clean |
| 6f2a93c7d | 25 00:43 | Merge sky (bundle-sky-b 44892c1a on T8 and bundle-fixes) onto the foliage and green stack | by hand, kept: engine.rs |
| cbfa8b5fd | 25 00:43 | Merge terrain T9 (d3b000961) onto the stack | clean |
| e65408156 | 25 00:43 | Merge train-clouds (67c6cbc51) onto the stack | clean |
| 7407f923a | 25 00:43 | Merge commit '119ce3495' into swarm/cost-grass-draw | clean |
| dd1262e56 | 25 00:43 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/cost-boulders | clean |
| 3dfb552ae | 25 00:43 | Merge swarm/air-dust into swarm/air-sum (log) | clean |
| f9bac1c8c | 25 00:43 | Merge swarm/air-smoke into swarm/air-sum (log) | clean |
| a7574d4ed | 25 00:43 | Merge swarm/air-rays into swarm/air-sum (log) | clean |
| 02383e942 | 24 22:37 | Merge swarm, terrain-b and boulders; wall blocks use the shared weathering channel (rock.slang | by hand, kept: app.slang, main.rs |
| 02951e5c1 | 25 00:50 | Merge origin/swarm/2026-12-25 (217f5607, foliage F8) into terrain train T9 | clean |
| 032e453e9 | 25 00:38 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into train-sky-s7 | clean |
| 03b935b51 | 25 00:52 | Merge commit 'c2afb25b6' into swarm/air-sum | clean |
| 03e55239f | 24 22:33 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/cliffs | clean |
| 09d935fab | 25 00:40 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-ecology | clean |
| 0a38d4a17 | 25 00:44 | Merge hour-1600 (59437efa) into bundle-fixes: the vv009 haze proposal is withdrawn | clean |
| 0dafbf69e | 25 00:57 | Merge remote-tracking branch 'origin/swarm/air-wet' into swarm/air-sum | clean |
| 1a3bc6fd5 | 25 00:37 | Merge swarm/scout-talusfans (b2c4045e2) into bundle-docs | clean |
| 1b883e44b | 25 00:25 | Merge origin/swarm/2026-12-25 into swarm/boulders | clean |
| 1eb5ee5cd | 25 00:41 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/test-wind | clean |
| 1f9b074d9 | 25 00:57 | Merge remote-tracking branch 'origin/swarm/air-rays' into swarm/air-sum | clean |
| 217f56070 | 25 00:37 | Merge origin/swarm/2026-12-25 (521029e0, terrain T8) into the foliage train | by hand, kept: alpine.rs |
| 25475f299 | 25 00:55 | Merge the swarm tip 217f56070 (foliage F8) into mx-build | clean |
| 25acb9126 | 24 22:03 | Merge remote-tracking branch 'origin/swarm/terrain-b' into swarm/audit-terrain | clean |
| 281b16049 | 25 00:47 | Merge swarm/doc-ecology (96b89bad9) into bundle-docs-2, documents only | clean |
| 2a1849895 | 25 00:47 | Merge swarm/doc-ground (00c9139d5) into bundle-docs-2, documents only | clean |
| 2a1b00436 | 25 00:49 | Merge swarm/doc-outputs (1b50dfde7) into bundle-docs-2, documents only | clean |
| 38b7d5e21 | 25 00:50 | Merge audit-ecology 09d935fa (canyon streams keep the stand's crowns) into bundle-green | clean |
| 3cd5d919a | 24 21:39 | Merge remote-tracking branch 'origin/swarm/terrain-b' into swarm/audit-terrain | clean |
| 3e671cc24 | 25 00:33 | Merge origin/swarm/2026-12-25 (6d547165) into swarm/cliffs: the tip's rock surface, wall block | by hand, kept: app.slang |
| 3e757deb4 | 25 00:47 | Merge swarm/doc-trees (e8cc04126) into bundle-docs-2, documents only | clean |
| 41c028c79 | 24 21:42 | Merge remote-tracking branch 'origin/swarm/terrain-b' into swarm/cliffs | clean |
| 4361d187b | 25 00:59 | Merge origin/swarm/2026-12-25 (7069f21e, terrain T9) into the foliage train | clean |
| 4362f15f6 | 25 00:47 | Merge swarm/doc-budgets (c43bcce38) into bundle-docs-2, documents only | clean |
| 498f98486 | 25 00:52 | Merge swarm/test-wind (1eb5ee5c) into the foliage train | clean |
| 4e5319475 | 25 00:51 | Merge origin/swarm/2026-12-25 (217f56070, foliage F9) into bundle-docs-2 | clean |
| 4e78dbe72 | 25 00:50 | Merge swarm/scout-talusfans (8f4792649) into bundle-docs-2, documents only | clean |
| 56e302d2f | 25 00:47 | Merge swarm/mergecheck-ground (7968ea78f) into bundle-docs-2, documents only | clean |
| 575fcadcf | 24 22:33 | Merge remote-tracking branch 'origin/swarm/terrain-b' into swarm/cliffs | clean |
| 584a02bb5 | 25 00:59 | Merge d858dc02b (aspen groves off by default) into mx-build | clean |
| 5c82599fa | 25 00:53 | Merge commit '4d0d8e45' into swarm/air-sum | clean |
| 5f4ebae2d | 25 00:57 | Merge remote-tracking branch 'origin/swarm/air-dust' into swarm/air-sum | clean |
| 69d6bfff6 | 25 00:52 | Merge swarm/cliffs (167e3095) into bundle-cliffs: steep near rock drawn as blocks | clean |
| 73a355b18 | 25 00:50 | Merge swarm/one-light (9f67eb88) into bundle-sky-f, last | by hand, kept: app.slang, build.rs, engine.rs |
| 76753b3ea | 25 00:48 | Merge swarm/audit-sky (9c9f8d03, cloud part of 73f01787) into bundle-sky-d | by hand, kept: engine.rs |
| 768af0994 | 25 00:49 | Merge swarm/src-air (411eb98b6) into bundle-docs-2, documents only | clean |
| 76d9e8395 | 25 00:49 | Merge swarm/src-snow (bed3ffd18) into bundle-docs-2, documents only | clean |
| 76ecdfff3 | 25 00:47 | Merge swarm/doc-water (7c815af37) into bundle-docs-2, documents only | clean |
| 83d476ecb | 25 00:37 | Merge swarm/scout-cloudstats (10d118862) into bundle-docs | clean |
| 8af1ce898 | 24 21:49 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-terrain | clean |
| 8f54f3672 | 25 00:49 | Merge camera-wb (a079d3be) onto the sky train S7 | by hand, kept: engine.rs, main.rs |
| 9031c3541 | 25 00:49 | Merge bundle-fixes 5224e7812 (agree-rock 0357bed7 taken out) into mx-build | clean |
| 90b22d71d | 25 00:37 | Merge swarm/scout-haze (bd9da5949) into bundle-docs | clean |
| 94c4249b0 | 25 00:47 | Merge swarm/src-camera (d286f8f5a) into bundle-docs-2, documents only | clean |
| 97680cdfc | 25 00:50 | Merge swarm/bundle-sky-d (76753b3e) into bundle-sky-e: night 3cee8890, season-spring, light, a | clean |
| 9dba8d35c | 25 00:44 | Merge swarm/bundle-docs (b02a0711) into terrain train T9: 13 approved documents and scripts | clean |
| 9f25f80ba | 25 00:55 | Merge the swarm tip 217f5607 (foliage with autumn, bark, plant shadows, grass) into bundle-gre | clean |
| a267764bc | 25 00:55 | Merge bundle-green-3 d8a5664a (canyon streams keep the stand's crowns) into mx-build | clean |
| a3e281eab | 25 00:37 | Merge swarm/scout-coverpattern (591f266e9) into bundle-docs | clean |
| a79c2f23a | 25 00:51 | Merge swarm/mergecheck-plants (939764450) into bundle-docs-2, documents only | clean |
| ac84e0964 | 25 00:58 | Merge terrain train T9 (7069f21e) into bundle-cliffs: brush on the lower ribs, three lost file | clean |
| acf45b808 | 25 00:37 | Merge swarm/scout-rocktone (1d3b04547) into bundle-docs | clean |
| b1dcd8c11 | 25 00:47 | Merge swarm/doc-core (8ab317244) into bundle-docs-2, documents only | clean |
| b6f8ac7f7 | 24 22:10 | Merge remote-tracking branch 'origin/swarm/audit-terrain' into swarm/terrain-b | clean |
| b972139df | 25 00:51 | Merge swarm/mergecheck-sky (8d6700f7d) into bundle-docs-2, documents only | clean |
| bd75f89a2 | 25 00:38 | Merge origin/swarm/2026-12-25 (521029e0, terrain T8) into bundle-docs | clean |
| be1fbb918 | 25 00:44 | Merge swarm/view-lake (c45b9dc6) into terrain train T10: stony rims along mountain lakes | clean |
| bf09ea754 | 24 23:48 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake | by hand, kept: engine.rs |
| c07b399f4 | 24 23:53 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/cliffs | clean |
| c2553c406 | 24 23:34 | Merge origin/swarm/2026-12-25 into swarm/cliffs; ADR 0127, README and log up to c14 | by hand, kept: main.rs |
| c45b9dc64 | 25 00:10 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake | clean |
| c76a59934 | 25 00:37 | Merge swarm/scout-lightratio (1865bd814) into bundle-docs | clean |
| ce3f3c735 | 25 00:44 | Merge swarm/boulders (ba2e8375) into terrain train T10: scree stones in the colour of their cl | clean |
| d286f8f5a | 25 00:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/src-camera | clean |
| d942bdd7e | 25 00:50 | Merge origin/swarm/2026-12-25 (217f5607) into the foliage train | clean |
| db515fc87 | 24 21:30 | Merge remote-tracking branch 'origin/swarm/terrain-b' into swarm/audit-terrain | clean |
| de3143ad5 | 25 00:37 | Merge swarm/scout-grassyear (b638177f7) into bundle-docs | clean |
| e48cb9460 | 25 00:37 | Merge swarm/hour-1600 (59437efa8) into bundle-docs | clean |
| eb73e2809 | 25 00:19 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/test-wind | clean |
| ede3bf038 | 25 00:37 | Merge swarm/scout-snowline (627547404) into bundle-docs | clean |
| f1bc55e88 | 25 00:37 | Merge swarm/scout-antialias (831d33cfb) into bundle-docs | clean |
| f1d83e83e | 25 00:41 | Merge origin/swarm/2026-12-25 into swarm/doc-budgets | clean |
| f2ca3a245 | 25 00:56 | Merge swarm/bundle-docs-2 (5e6476d4) into terrain train T9: documents and measuring scripts | clean |
| f49db9a62 | 25 00:37 | Merge swarm/hour-1300 (11ee62353) into bundle-docs | clean |
| fd7c81ab8 | 25 00:54 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | by hand, kept: engine.rs |
| fdeae9998 | 25 01:00 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| fe30c3c6b | 24 21:42 | Merge remote-tracking branch 'origin/swarm/boulders' into swarm/cliffs | clean |
| ff1848f6d | 25 00:52 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/air-sum | clean |
| 536cd3b39 | 25 00:56 | Merge origin/swarm/2026-12-25 (217f5607, foliage F9) into bundle-fixes | by hand, kept: Cargo.toml, engine.rs |
| acd9501cc | 25 01:03 | Merge train-sky-s7 (fdeae9998) into bundle-sky-f | by hand, kept: engine.rs |
| d5d66bd35 | 25 01:03 | Merge origin/swarm/2026-12-25 (7069f21e1, F8 and T9) into bundle-sky-f | by hand, kept: engine.rs, pass.rs |
| e1b296fa1 | 25 01:08 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | by hand, kept: optics.slang, pass.rs |
| 5d9e9faa3 | 25 01:02 | Merge foliage train F9 (4361d187b) into the terrain train | clean |
| 03078e602 | 25 01:01 | Merge swarm/mh-4-fixes-f9 (2b1dcf9b, bundle-fixes without agree-rock) into the terrain train | clean |
| 1f18fea65 | 25 01:07 | Merge swarm/bundle into the sky train (acd9501cc) | clean |
| 09622c4a8 | 25 01:04 | Merge swarm/slopes (8122324c) into terrain train T11: hillsides with their own cover, no tan s | by hand, kept: app.slang |
| 1337b82b8 | 24 22:43 | Merge origin/swarm/2026-12-25 into swarm/slopes | by hand, kept: app.slang |
| 52345e060 | 25 01:12 | Merge the swarm tip 5d9e9faa3 (terrain T9, fixes, foliage F9) into bundle-green | clean |
| ee98bd822 | 25 01:14 | Merge swarm/bundle-green-4 (2a48e27a) into the foliage train | clean |
| 804f6f680 | 25 01:12 | Merge origin/swarm/2026-12-25 (5d9e9faa) into the foliage train | clean |
| 758fd1a9d | 25 01:06 | Merge swarm/audit-lighting (3c5da84b) into the foliage train | clean |
| 9593b6c34 | 25 01:17 | Merge swarm/train-sky-s8 (dce250f47) into terrain train T11 | clean |
| b3ce2b37b | 25 01:18 | Merge origin/swarm/2026-12-25 (dce250f4, sky S8) into the foliage train | clean |
| fe1f8cb4d | 25 01:17 | Merge commit '3c5da84b' into train-sky-s9 | clean |
| aafd6d8fa | 25 01:21 | Merge the swarm tip dce250f4 (sky bundle) into bundle-green | clean |
| 5c56598b3 | 25 01:08 | Merge origin/swarm/2026-12-25 (5d9e9faa, fixes train) into bundle-snow | clean |
| 733383bee | 25 01:04 | Merge swarm/scout-snowwater-snow (b9d4b5eb) into bundle-snow: snow lies by terrain, wind and s | clean |
| 8a17a9bef | 25 01:22 | Merge origin/swarm/2026-12-25 (9593b6c3, terrain T11) into the foliage train | clean |
| 2a6268008 | 25 01:16 | Merge remote-tracking branch 'origin/swarm/air-sum' into swarm/air-inversion | clean |
