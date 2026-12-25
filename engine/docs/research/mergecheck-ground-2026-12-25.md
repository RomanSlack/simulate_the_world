# Did the merges keep what was approved? Ground, rock, water and snow (2026-12-25)

Lane `mergecheck-ground`. Scope: terrain, terrain-micro, geology, materials, soil, water-lakes, water-rivers, wetland, snow-ice, the alpine files of ecology, and the matching parts of `apps/stw`. Everything here was checked with git and by reading. Nothing was built or rendered.

## Result

The swarm branch (tip 521029e00, terrain train T8) and the bundles rock, water and fixes hold the approved text in these files. No repair was needed there.

| Where | Finding | State |
|---|---|---|
| orbit, merge 5e5704c0e, `terrain/src/albedo.rs` | the approved check of `STW_ALBEDO_DIR` (from 8e519d76) is gone | open in the lane's local tip 409a9c86f, not in the swarm branch; `merge/changes/orbit-mergecheck.md` |
| boulders-b2, merge b47aeb0ef, `terrain-micro/src/deposit_pass.rs:178` | half a line left over, cannot compile | gone at the lane's present tip |
| water-snow-b2, merge 5d4772ff5, `snow-ice/src/depth.rs:152` | half a line left over, cannot compile | gone in 91df6747b |
| shared rr-cache, entry f5ffd396, `geology/shaders/rockface.slang` | holds agree-talus' interim stone colours and replays them when plain boulders meets agree-rock | no branch tip holds them; can strike again once bundle-fixes has landed |

## The merge mh-3 named

cea669916 (boulders ba2e8375 onto bundle-rock) is right. Boulders' 0.07 and 0.13 for loose stones and agree-rock's measured cliff mean are both there. The one conflict, the last division in `rock_face`, was solved by hand: a loose stone is divided by 0.82 times the old palette mean, the value its lane judged. By reading, stones whose joint levels have faded are up to about 15 % brighter than in the lane's pictures, because agree-rock raised the tone of a faded joint level from 0.93 to 0.986. agree-talus' `rf_stone_mean` (0.028, 0.278, 0.288, 0.354, 0.180) was fitted to the new tone and should replace it when that lane lands.

Other merges that took agree-rock or agree-talus: 1a6f4da74, 84f9d1473, 4af7986ec and 51cbd9394 are clean. 10db26a65 (agree-talus) holds the interim numbers in its history, replaced in 93dc04e80.

## Looked like a loss, is none

- Conifers inside the foothill thickets (`engine.rs`, lost in 1e231f45d and 54e4cd239): the rule moved into the conifer placement (`TakenFn`).
- The island trees' own latitude (`ecology/src/alpine.rs`, lost in 0dfa6322e): there in other words, with its test.
- `r.dir = -g / gl` in terrain-b, cliffs, boulders and others: merging them with the tip keeps the corrected `g / gl` (tried with git).
- The materials ground grid of valley-floor: moved to a worker by int-perf-grid e37bf808, which holds d40e48e1.
- `bc78f2ca8` (mh-4-cliffs) and `e2fa8ae86` (joint-union, terrain-b) keep the lane's own older rock surface. For cliffs, a trial merge with the tip only adds its wall blocks and keeps `g / gl`.
- The tarn test in `lakes.slang`: widened by one pixel on purpose (40677028f).

## Before bundle-fixes and cliffs or boulders meet

A trial merge of bundle-fixes with cliffs, boulders or boulders-b2 conflicts in `rockface.slang`. Read the hunk before `git add`, also when git reports it as solved from the rr-cache: agree-rock's `p.mean`, `RF_JOINT_TONE = 0.986` and `r.dir = g / gl` must stay, and `git grep -n "0.40 \* p.body"` must find nothing.

## Method and limits

1. `git show --remerge-diff`, one merge at a time, for the 281 merges below: those in the swarm branch, trains T8 and S7 and the bundles rock, water, fixes, audits and sky since 13189f18, seen until 00:36. It shows what a person or rerere put in place of git's own result. 53 have hand-made parts in code files of this scope. I read them, except that in the merges of plants, camera, motion, weather and night I only searched `engine.rs`, `main.rs` and `app.slang` for lines about ground, rock, water and snow.
2. Each line a captain's merge brought from a lane was looked up in the tips 6d5471657, 521029e00, 51cbd9394 and cea669916, and each line it removed was checked for a return. Missing lines were traced to the commit that changed them, or judged by reading to be the lane's own later wording.
3. 392 lane merges that had not landed at 00:34 were scanned the same way. 48 have hand-made parts in these files. Not read, because they are plants and light in `app.slang` or a script: 012992436, 55e473eaf, 590629893, 6434f311b, 6a4de5c51, 6df16be1b, 734bf7f85, 7f48062ac, edf4f6e30, e8c4cc5ae.

Not covered: logs and README text, later merges, and whether a clean merge of two approved changes looks right. `git log --stdin --remerge-diff` over many merges gave wrong hunks in the second batch, so do not trust it without single runs.

## All 281 merges

"clean" means git's own result in the code files of this scope; "by hand" names the files where it differs. No approved text of this scope was found lost in any of them.

| Merge | Merged side | Time | Subject | Result |
|---|---|---|---|---|
| 761017b91 | 1cb062b38 | 21:14 | Merge remote-tracking branch 'origin/swarm/conifer-a' into swarm/conifer-near | clean |
| 9e1fda8f9 | 34c4f8f80 | 21:23 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/alpine | clean |
| eedbc5e04 | 34c4f8f80 | 21:26 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| 4b1ec3022 | 34c4f8f80 | 21:26 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/aspen | clean |
| 423741e54 | 8ace7cb3e | 21:27 | Merge valley-trees; aspen: straight leader, measured leaf optics, canopy closes behind thi | clean |
| 0d3fabe71 | 74450c327 | 21:27 | Merge camera-optics-0015 (photo signature, PR 18) into the swarm base; lens blur off by de | by hand: stw/src/main.rs |
| dcfed7635 | 34c4f8f80 | 21:27 | Merge swarm base into camera | clean |
| 4fbed2ea7 | 34c4f8f80 | 21:29 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/night | clean |
| be8b9de5e | 34c4f8f80 | 21:31 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/perf | clean |
| c75eb1a0a | 34c4f8f80 | 21:32 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| 79f9192dc | 34c4f8f80 | 21:33 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/gi | clean |
| 88a9b39c8 | 8edf3dee6 | 21:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/gi | clean |
| 0ad3a250c | e5178346d | 21:37 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/alpine | clean |
| 9629f4a33 | e5178346d | 21:38 | Merge origin/swarm/2026-12-25 into swarm/perf | clean |
| ce2a13bcf | e5178346d | 21:41 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-snowwater | clean |
| b063a44dc | e5178346d | 21:41 | Merge swarm base into terrain-a | clean |
| 5b11f0ba5 | e5178346d | 21:42 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/weather | clean |
| 20bb48d1e | e5178346d | 21:42 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/aspen | clean |
| 5dcc990c8 | f6a930854 | 21:42 | Merge remote-tracking branch 'origin/audit-plants/aspen' into swarm/aspen | clean |
| 7d21b29a1 | e5178346d | 21:43 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/night | clean |
| aaa5ef546 | e5178346d | 21:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-continuity | clean |
| 4707726c2 | e61342893 | 21:44 | Merge the plant audit's shrub fixes | clean |
| c1c1d2f2f | e5178346d | 21:44 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| d88f33c41 | e5178346d | 21:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-skylight | clean |
| 3156b6c7d | e5178346d | 21:47 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/motion | clean |
| f7b3c05c5 | e5178346d | 21:47 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-light | clean |
| 76c0667e2 | e5178346d | 21:48 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/gi | clean |
| b731311ae | e5178346d | 21:50 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/valley-floor | clean |
| 4c6b78515 | e5178346d | 21:51 | Merge origin/swarm/2026-12-25 into swarm/wind; single leaves answer the shared wind | clean |
| 0336c2645 | e5178346d | 21:51 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/clouds | clean |
| 6d6563b88 | e5178346d | 21:53 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/orbit | clean |
| b7fb3b74d | e5178346d | 21:54 | Merge origin/swarm/2026-12-25 into swarm/conifer-near | clean |
| 2f53abe0b | e5178346d | 21:58 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-water | clean |
| 2a39fa893 | e5178346d | 22:00 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/camera | clean |
| f042fdee0 | f1b02015a | 22:00 | Merge remote-tracking branch 'origin/swarm/water-snow' into swarm/audit-water | clean |
| 55569190e | e5178346d | 22:00 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-streaming | clean |
| 843b372bd | e5178346d | 22:01 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/flowers | clean |
| 7c15b00a3 | e5178346d | 22:07 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| ef764ceed | f042fdee0 | 22:10 | Merge remote-tracking branch 'origin/swarm/audit-water' into swarm/water-snow | clean |
| 9629eb109 | 4dcbe5aed | 22:14 | Merge remote-tracking branch 'origin/audit-plants/conifer-near' into swarm/conifer-near | clean |
| 7db02bce0 | e5178346d | 22:16 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-antialias | clean |
| 32ab46422 | 51eca2c7b | 22:16 | Merge remote-tracking branch 'origin/swarm/grass' into swarm/scout-antialias | clean |
| 7e8cab67a | cfe4ac50c | 22:17 | Merge remote-tracking branch 'origin/swarm/water-snow' into swarm/scout-snowwater | by hand: snow-ice/shaders/snow.slang, water-rivers/shaders/rivers.slang |
| cfd61f34b | c2cdcf579 | 22:18 | Merge remote-tracking branch 'origin/swarm/conifer-a' into swarm/conifer-b | clean |
| f3890e3a9 | 31b22bbff | 22:26 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/water-snow | clean |
| 0f18ff203 | 7a6ff3995 | 22:27 | Merge swarm/scout-skylight: scattering table directions crowded at the horizon; drop the f | clean |
| ac3a8cfa5 | 51eca2c7b | 22:27 | Merge swarm/grass 51eca2c7 with the perf lane's indexed blades and canopy early-outs | clean |
| 2c7cf75e2 | 31b22bbff | 22:27 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| 043b8befd | 31b22bbff | 22:28 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/flowers | clean |
| d8b5e2d60 | 31b22bbff | 22:31 | Merge origin/swarm/2026-12-25 into swarm/clouds | clean |
| 2172becfc | 31b22bbff | 22:32 | Merge origin/swarm/2026-12-25 into swarm/night | by hand: stw/shaders/app.slang, stw/src/engine.rs |
| 16adc5ec7 | 31b22bbff | 22:32 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-valley | clean |
| 3ead8eb09 | 5c5bb9d5d | 22:34 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-streaming | clean |
| ff8079840 | 5c5bb9d5d | 22:34 | Merge origin/swarm/2026-12-25 into swarm/valley-trees | clean |
| c1b0590e7 | ac3a8cfa5 | 22:34 | Merge branch 'swarm/int-perf-grass' into swarm/perf | clean |
| 2dfc6989c | 5c5bb9d5d | 22:34 | Merge origin/swarm/2026-12-25 (grass, valley-trees, sky train) into swarm/perf | clean |
| 82aa0cabe | 5c5bb9d5d | 22:34 | Merge origin/swarm/2026-12-25 into swarm/conifer-b | clean |
| d733485b9 | 5c5bb9d5d | 22:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/camera | clean |
| b6204f680 | 5c5bb9d5d | 22:36 | Merge swarm/2026-12-25 into swarm/weather | by hand: stw/src/engine.rs |
| 20e468fda | 5c5bb9d5d | 22:36 | Merge origin/swarm/2026-12-25 into swarm/valley-floor | by hand: stw/shaders/app.slang |
| 0dfa6322e | 9b1a03f07 | 22:36 | Merge remote-tracking branch 'origin/swarm/alpine' into swarm/view-lake; alpine: straight  | by hand: ecology/shaders/alpine.slang, ecology/src/alpine.rs |
| 0db7b56ad | 5c5bb9d5d | 22:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake | by hand: stw/build.rs |
| 128271af8 | 5c5bb9d5d | 22:37 | Merge origin/swarm/2026-12-25 into swarm/aspen (grass colours kept, brome and uncured fore | clean |
| 8c0f604f5 | 5c5bb9d5d | 22:38 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/grass | clean |
| f7644b18d | 5c5bb9d5d | 22:39 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-light | clean |
| 8fd2caac7 | 5c5bb9d5d | 22:39 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-antialias | clean |
| 6ddbee1d8 | 5c5bb9d5d | 22:39 | Merge origin/swarm/2026-12-25 into swarm/scout-skylight | clean |
| d3d13ae82 | 0b5805213 | 22:40 | Merge swarm/water-snow into the swarm branch (0b580521 approved) | clean |
| 2e6c4f04b | 497f93845 | 22:40 | Merge swarm/audit-core into the swarm branch (497f9384 approved) | clean |
| d4c9e2bdd | 938899507 | 22:40 | Merge swarm/perf into the swarm branch (93889950 approved) | clean |
| 6352e36ee | f1fabe8b7 | 22:40 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| e25d480a6 | f1fabe8b7 | 22:40 | Merge origin/swarm/2026-12-25 into swarm/conifer-a | clean |
| c139efea4 | c2cdcf579 | 22:40 | Merge swarm/conifer-a (c2cdcf57) into swarm/conifer-near | clean |
| 4eb152f4d | f1fabe8b7 | 22:41 | Merge swarm base into terrain-a: light's lateral page requests, terrain-a's 7 levels and 4 | by hand: stw/src/horizon.rs |
| 9751e8500 | f1fabe8b7 | 22:41 | Merge origin/swarm/2026-12-25 into swarm/conifer-near; near snags snap at the spires' heig | clean |
| 850caa4dc | f1fabe8b7 | 22:43 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/alpine | clean |
| 86e0e7a49 | 0db7b56ad | 22:43 | Merge remote-tracking branch 'origin/swarm/view-lake' into swarm/alpine | by hand: ecology/shaders/alpine.slang |
| 688e36a18 | f1fabe8b7 | 22:43 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/motion | clean |
| e12df9dc8 | f1fabe8b7 | 22:43 | Merge origin/swarm/2026-12-25 into swarm/wind; the grass lane's far wisps and snapped blad | clean |
| 39a3556c5 | f1fabe8b7 | 22:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-valley | clean |
| af627a876 | f1fabe8b7 | 22:44 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-light | clean |
| 4dcfde84e | f1fabe8b7 | 22:44 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| f468bd66c | f1fabe8b7 | 22:45 | Merge origin/swarm/2026-12-25 into swarm/gi; leaves.slang back to the shared foliage light | by hand: stw/shaders/app.slang |
| 8b53a91f3 | f1fabe8b7 | 22:48 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/flowers | clean |
| 8d2910044 | f1fabe8b7 | 22:48 | Merge origin/swarm/2026-12-25 into swarm/valley-floor | by hand: stw/shaders/app.slang |
| 1fb5a3fb7 | 68338a7d6 | 22:48 | Merge origin/swarm/2026-12-25 into the sky train | clean |
| 51ec4f1a9 | 68338a7d6 | 22:49 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/orbit | clean |
| 85e77a201 | a0774e505 | 22:50 | Merge swarm/optics into the sky train (a0774e50 approved, documents only) | clean |
| 90b891842 | 4ff06bca0 | 22:50 | Merge swarm/audit-light into the sky train (4ff06bca approved) | clean |
| 8cf52c20d | 75c136134 | 22:50 | Merge swarm/audit-sky into the sky train (75c13613 approved) | clean |
| 47dee3b95 | 170181f3a | 22:50 | Merge remote-tracking branch 'origin/swarm/water-snow' into swarm/scout-snowwater | by hand: snow-ice/shaders/snow.slang, snow-ice/src/lay.rs, water-rivers/shaders/rivers.slang |
| 85f191e0d | 68338a7d6 | 22:51 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake | clean |
| 87476220c | be7cb9efd | 22:51 | Merge remote-tracking branch 'origin/swarm/alpine' into swarm/view-lake | clean |
| b21da497c | 68338a7d6 | 22:53 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/scout-streaming | clean |
| 1fe55742c | 68338a7d6 | 22:53 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/conifer-b | clean |
| 1643311e3 | 68338a7d6 | 22:55 | Merge origin/swarm/2026-12-25 into swarm/scout-skylight | clean |
| 6911cd3a4 | 2aaa59b91 | 22:55 | Merge swarm/aspen (2aaa59b9) into the swarm branch | clean |
| d0b38b8b9 | a2d7b6204 | 22:56 | Merge swarm/shrubs (a2d7b620) into the swarm branch | clean |
| 66b8b78ba | 3fdb27765 | 22:56 | Merge origin/swarm/2026-12-25 into swarm/night | by hand: stw/src/engine.rs |
| e85a33b60 | 3fdb27765 | 22:56 | Merge origin/swarm/2026-12-25 into swarm/valley-floor | by hand: materials/src/lib.rs |
| 1124e3a4b | 3fdb27765 | 22:56 | Merge origin/swarm/2026-12-25 into the sky train (3fdb2776) | clean |
| 04265f2cc | 37f1abeaa | 22:57 | Merge swarm/motion into the sky train (37f1abea) | by hand: stw/src/engine.rs, stw/src/main.rs |
| 399e54982 | b21da497c | 22:57 | Merge swarm/scout-streaming into the sky train (b21da497) | clean |
| 6f793f3a7 | 361f5c5bf | 22:57 | Merge swarm/orbit into the sky train (361f5c5b) | clean |
| 744959438 | e12df9dc8 | 22:57 | Merge swarm/wind (e12df9dc) into the swarm branch | by hand: stw/src/engine.rs |
| 7a72892b6 | e8659542a | 22:57 | Merge swarm/grass (e8659542) into the swarm branch | clean |
| a41baa1f0 | 8b53a91f3 | 22:57 | Merge swarm/flowers (8b53a91f) into the swarm branch | by hand: stw/Cargo.toml, stw/src/engine.rs, stw/src/main.rs |
| 6f2dc71b1 | ee702822d | 22:57 | Merge swarm/scout-antialias into the sky train (ee702822) | by hand: stw/src/engine.rs |
| 507a80213 | b24aaf1d5 | 22:57 | Merge swarm/wetland (b24aaf1d) into the swarm branch | by hand: stw/Cargo.toml |
| f1e2a774b | a1238c0bf | 22:57 | Merge swarm/conifer-a (a1238c0b) into the swarm branch | by hand: stw/shaders/app.slang |
| 1addb8e49 | 3fdb27765 | 22:57 | Merge swarm/2026-12-25 into grass; far slopes keep their sun | clean |
| d47d5d685 | a2d7b6204 | 22:57 | Merge swarm/shrubs a2d7b620 into swarm/int-perf-shrubs2 | clean |
| 7d75f153a | b8c872e75 | 22:58 | Merge swarm/conifer-near (b8c872e7) into the swarm branch | by hand: stw/src/engine.rs |
| 1112321f7 | 13189f182 | 22:59 | Merge origin/swarm/2026-12-25 into swarm/conifer-near; gallery images | clean |
| f6018722e | 4f009d788 | 22:59 | Merge swarm/valley-trees-with-aspen (4f009d78) into the swarm branch | by hand: ecology/shaders/season.slang, ecology/src/clones.rs, stw/src/engine.rs |
| 3fe6ad47e | 13189f182 | 22:59 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/weather | clean |
| 35acde368 | 68338a7d6 | 23:00 | Merge origin/swarm/2026-12-25 into swarm/clouds | clean |
| 77b34c007 | 13189f182 | 23:00 | Merge origin/swarm/2026-12-25 (13189f18, rock and boulders) into the foliage train | clean |
| 560fa5f7a | 13189f182 | 23:00 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/grass | clean |
| 4ff67e093 | 13189f182 | 23:01 | Merge origin/swarm/2026-12-25 into swarm/boulders | clean |
| bc69851d5 | 13189f182 | 23:02 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/clouds | clean |
| 928185a0a | 13189f182 | 23:02 | Merge origin/swarm/2026-12-25 into the sky train | clean |
| 1b007720e | 13189f182 | 23:03 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| be0e55f2d | 13189f182 | 23:04 | Merge swarm base into terrain-a | clean |
| d7e6f1e69 | 44cb9d7b1 | 23:06 | merge alpine 44cb9d7b into view-lake (alpine's joint blocks, darker walls, rock test; view | by hand: ecology/shaders/alpine.slang, stw/src/alpine.rs, stw/src/engine.rs |
| ff1fb50f5 | 13189f182 | 23:06 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake | clean |
| b60463410 | 13189f182 | 23:06 | Merge origin/swarm/2026-12-25 into swarm/water-snow | clean |
| 8dfe2d8aa | 13189f182 | 23:06 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/alpine | clean |
| b873cc370 | 13189f182 | 23:06 | Merge origin/swarm/2026-12-25 into swarm/gi (gallery index only) | clean |
| 3fda5201e | 13189f182 | 23:06 | Merge origin/swarm/2026-12-25 into swarm/shrubs | clean |
| 994586d01 | 13189f182 | 23:07 | Merge origin/swarm/2026-12-25 (conifer train) into swarm/conifer-b | clean |
| d15f67cbb | 13189f182 | 23:09 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/one-light | clean |
| c4cb73e5e | 13189f182 | 23:10 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/camera | clean |
| af40886e5 | 015c2be83 | 23:10 | Merge the sky train s5 into swarm/perf | clean |
| 89bcd4cba | 13189f182 | 23:12 | Merge origin/swarm/2026-12-25 into swarm/conifer-a | clean |
| 9a4456e6d | 13189f182 | 23:14 | Merge origin/swarm/2026-12-25 (conifer and terrain trains) into swarm/wind | clean |
| 21583bcd9 | fd3415075 | 23:14 | Merge origin/swarm/scout-snowwater: pools, lips and jumps in creeks, terrain-driven snow l | by hand: water-rivers/shaders/rivers.slang |
| 54e4cd239 | 8390e62ad | 23:14 | Merge swarm/int-perf-shrubs2 (8390e62a) into the foliage train | clean |
| 752df8b75 | 1112321f7 | 23:14 | Merge swarm/conifer-near (1112321f) into the foliage train | clean |
| 96c2d4102 | a00b940ad | 23:14 | Merge swarm/wetland (a00b940a) into the foliage train | clean |
| ced9dd6b1 | bd7647022 | 23:14 | Merge swarm/wind (bd764702) into the foliage train | clean |
| dc0e1a046 | 560fa5f7a | 23:14 | Merge swarm/grass (560fa5f7) into the foliage train | clean |
| b5bbe9ec2 | b4e7c87eb | 23:14 | Merge swarm/scout-crowns-near (b4e7c87e) into the foliage train | clean |
| 799071d19 | be7cb9efd | 23:15 | Merge swarm/alpine (be7cb9ef) into terrain train T5b | clean |
| c9e36403a | 7dd590957 | 23:15 | Merge swarm/terrain-a (7dd59095) into terrain train T5b | clean |
| cab665485 | 39a3556c5 | 23:15 | Merge swarm/view-valley (39a3556c) into terrain train T5b | clean |
| 281906ff0 | 85f191e0d | 23:15 | Merge swarm/view-lake (85f191e0) into terrain train T5b | clean |
| 8f21784ed | e85a33b60 | 23:15 | Merge swarm/valley-floor (e85a33b6) into terrain train T5b | clean |
| eb8afcc15 | d4c3231d0 | 23:15 | Merge swarm/perf into the sky train (d4c3231d) | clean |
| 01bec6732 | b873cc370 | 23:15 | Merge swarm/gi into the sky train (b873cc37) | clean |
| 1d7bb8261 | 1643311e3 | 23:15 | Merge swarm/scout-skylight into the sky train (1643311e) | clean |
| 4c93ef904 | 8539b0a81 | 23:15 | Merge swarm/weather into the sky train (8539b0a8) | clean |
| b80473e3c | dc1417941 | 23:15 | Merge swarm/water-snow into the sky train (dc141794) | clean |
| e043e15a9 | 339f15d45 | 23:15 | Merge swarm/audit-core into the sky train (339f15d4) | clean |
| a7aa6195f | 13189f182 | 23:17 | Merge origin/swarm/2026-12-25; aspens at true size afar, on soil below 40 degrees, under t | by hand: stw/shaders/app.slang, stw/src/engine.rs |
| a94b7f27b | da00eb9c4 | 23:18 | Merge swarm/grass (da00eb9c) into the foliage train | clean |
| ade7cad80 | f413031fc | 23:18 | Merge swarm/conifer-a (f413031f) into the foliage train | clean |
| 1e231f45d | 5c936a4ae | 23:18 | Merge swarm/shrubs (5c936a4a) into the foliage train | clean |
| 2ba10f0b6 | 8f46edb87 | 23:18 | Merge swarm/valley-trees-with-aspen (8f46edb8) into the foliage train | clean |
| 874fc1082 | 1cdb7686d | 23:18 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/grass | clean |
| 0b4e29da5 | 9a4456e6d | 23:18 | Merge swarm/wind (9a4456e6) into the foliage train | clean |
| 769515314 | 1cdb7686d | 23:19 | Merge origin/swarm/2026-12-25 into swarm/orbit | clean |
| 2903aef67 | 1cdb7686d | 23:20 | Merge swarm/origin/swarm-branch into the sky train (origin/swarm/2026-12-25) | by hand: stw/src/engine.rs, water-rivers/src/lib.rs |
| 3e10239ec | 31578f7b1 | 23:20 | Merge swarm/conifer-near (31578f7b) into the foliage train | clean |
| 9ca842156 | 3af2b3384 | 23:21 | Merge swarm/conifer-b (3af2b338) into the foliage train | clean |
| 7d124bbb1 | 1cdb7686d | 23:21 | Merge origin/swarm/2026-12-25 into swarm/night | by hand: stw/src/engine.rs |
| f73db6f62 | 1cdb7686d | 23:23 | Merge origin/swarm/2026-12-25 (1cdb7686, foliage F3) into terrain train T5b | by hand: ecology/src/lib.rs, stw/shaders/app.slang, stw/src/engine.rs, terrain/src/gpu.rs |
| 2dbabc2ea | 1cdb7686d | 23:23 | Merge origin/swarm/2026-12-25 into swarm/scout-crowns-near | clean |
| 5f851b3d3 | 81d2665e8 | 23:24 | merge alpine 81d2665e into view-lake | by hand: stw/src/alpine.rs |
| 324209388 | 1cdb7686d | 23:24 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/view-lake (Drummond will | by hand: ecology/src/lib.rs, stw/src/engine.rs |
| daffa0e73 | 1cdb7686d | 23:25 | Merge origin/swarm/2026-12-25 into swarm/water-snow; crisper creek foam, less chrome in po | by hand: stw/src/engine.rs, water-rivers/shaders/rivers.slang, water-rivers/src/lib.rs |
| 6d878ef1d | 0b4e29da5 | 23:25 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/light | clean |
| 9d9d53ac0 | 1cdb7686d | 23:26 | Merge origin/swarm/2026-12-25 (foliage F3): the shared near leaf outline replaces mine | clean |
| 40c8a450f | 0b4e29da5 | 23:26 | Merge origin/swarm/2026-12-25 (0b4e29da, foliage F4) into terrain train T5b | clean |
| 43c07f4fc | 0b4e29da5 | 23:26 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/flowers | clean |
| 344eba75c | 0b4e29da5 | 23:26 | Merge origin/swarm/2026-12-25 into swarm/valley-floor | by hand: stw/shaders/app.slang, terrain/src/gpu.rs |
| 154629368 | 0b4e29da5 | 23:33 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| b55111308 | 0b4e29da5 | 23:35 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wetland | clean |
| 29478eafe | 0b4e29da5 | 23:35 | Merge origin/swarm/2026-12-25 (0b4e29da) into swarm/camera | clean |
| fad7381ae | 154629368 | 23:35 | Merge swarm/s5 into the sky train (train-sky-s5) | by hand: stw/src/engine.rs |
| 629f50719 | 1b83ea0b0 | 23:35 | Merge swarm/audit-sky into the sky train (1b83ea0b) | clean |
| eec20a080 | 40c8a450f | 23:36 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/wind | clean |
| 26dab8cc8 | d40e48e1e | 23:36 | Merge swarm/valley-floor (d40e48e1) into terrain train T6 | clean |
| 0d65903b8 | f7794cd5e | 23:36 | Merge swarm/terrain-a (f7794cd5) into terrain train T6 | clean |
| 197681061 | 83779b4fe | 23:36 | Merge swarm/boulders (83779b4f) into terrain train T6: three storeys of blocks, none on cr | by hand: terrain-micro/src/talus.rs |
| a8bf91e42 | 40c8a450f | 23:37 | Merge origin/swarm/2026-12-25 into swarm/valley-trees-with-aspen | clean |
| 4af3eb0bf | c752301ba | 23:37 | Merge swarm/winter-treemap (c752301b) into the foliage train | clean |
| a73399313 | 2dbabc2ea | 23:37 | Merge swarm/scout-crowns-near (2dbabc2e) into the foliage train | clean |
| 5f884f68c | 72d3a640e | 23:37 | Merge swarm/audit-continuity (72d3a640) into the foliage train | by hand: stw/shaders/app.slang |
| c99526b03 | 40c8a450f | 23:38 | Merge origin/swarm/2026-12-25 (40c8a450, terrain T5b) into the foliage train | clean |
| e72d15709 | 40c8a450f | 23:38 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| bbaeb1a02 | 40c8a450f | 23:38 | Merge origin/swarm/2026-12-25 (40c8a450) into swarm/one-light | by hand: stw/build.rs, stw/shaders/app.slang, stw/src/engine.rs, water-lakes/build.rs |
| 05907c91e | 40c8a450f | 23:39 | Merge origin/swarm/2026-12-25 (40c8a450, terrain T5) into swarm/camera | clean |
| 362d8dd10 | 40c8a450f | 23:39 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/night | clean |
| 95e75fdfc | 40c8a450f | 23:41 | Merge origin/swarm/2026-12-25 into swarm/clouds | clean |
| 7f36c81b3 | e37bf808d | 23:44 | Merge swarm/int-perf-grid (e37bf808) into terrain train T6 | clean |
| 29041e098 | 43c07f4fc | 23:44 | Merge swarm/flowers (43c07f4f) into the foliage train | clean |
| a020695c5 | 9aa8fb7c4 | 23:44 | Merge swarm/valley-trees (9aa8fb7c) into the foliage train | clean |
| 96d31b456 | 324209388 | 23:44 | Merge swarm/view-lake (32420938) into terrain train T6: no conifers in the lakes, mountain | by hand: stw/src/engine.rs |
| a9af3d1bc | 40c8a450f | 23:46 | Merge origin/swarm/2026-12-25 (40c8a450, foliage F4 and terrain T5b) into swarm/grass | clean |
| 07113ae38 | 0602126f1 | 23:46 | Merge swarm/weather (0602126f) into the sky train | clean |
| 64866dc2e | e72d15709 | 23:46 | Merge train-sky-s5 (e72d1570, on 40c8a450) into the S6 base | clean |
| d07bb6224 | e72d15709 | 23:46 | Merge train-sky-s5 (e72d1570, on 40c8a450) into the sky train S6 | clean |
| 0e24b5903 | 40c8a450f | 23:48 | Merge origin/swarm/2026-12-25 (40c8a450) | clean |
| b2c808660 | c4cb73e5e | 23:48 | Merge swarm/camera (c4cb73e5) onto the S6 sky train | by hand: stw/src/engine.rs |
| a55984b94 | 7d124bbb1 | 23:49 | Merge swarm/night (7d124bbb) into the sky train | by hand: stw/src/engine.rs |
| d6e7bc833 | e72d15709 | 23:49 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| 1e2b7bcb8 | e72d15709 | 23:50 | Merge origin/swarm/2026-12-25 (e72d1570, sky) into terrain train T6 | clean |
| a818f2264 | c914132a9 | 23:50 | Merge swarm/motion into the sky train (c914132a) | clean |
| ce46376ea | 304ec78f7 | 23:50 | Merge branch 'swarm/mh-5-weather' into swarm/mh-5-night | clean |
| 8d128b10d | 3220099b5 | 23:51 | Merge swarm/weather into the sky train (3220099b) | clean |
| cfa464f06 | 8e519d765 | 23:51 | Merge swarm/orbit into the sky train (8e519d76) | by hand: terrain/src/albedo.rs, terrain/src/height.rs, terrain/src/pages.rs |
| 58678de5b | 2df503e06 | 23:51 | Merge swarm/mh-6-camera (camera c4cb73e5) onto S6 with weather and night (swarm/mh-5-night | by hand: stw/src/engine.rs, stw/src/main.rs |
| 3985988ec | cb31ab3e0 | 23:51 | Merge swarm/water-snow into the sky train (cb31ab3e) | by hand: stw/src/engine.rs, water-lakes/shaders/lakes.slang, water-lakes/src/pass.rs |
| d3962da89 | e72d15709 | 23:51 | Merge origin/swarm/2026-12-25 (e72d1570, sky S5) into the foliage train | clean |
| 2377c28cc | e72d15709 | 23:51 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/light | clean |
| 9af62f19c | 3985988ec | 23:52 | Merge train-sky-s6 (3985988e) into swarm/mh-5-night | clean |
| 558bfc67f | 40c8a450f | 23:52 | Merge origin/swarm/2026-12-25 into swarm/water-snow; logs and pictures of handover 4 | by hand: stw/src/engine.rs, water-lakes/shaders/lakes.slang, water-lakes/src/pass.rs |
| 12d00a26a | e72d15709 | 23:54 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/valley-floor | clean |
| 81be9d584 | 558bfc67f | 23:54 | Merge swarm/water-snow (558bfc67: pictures and logs, same code as cb31ab3e) | clean |
| 196833578 | e72d15709 | 23:55 | Merge origin/swarm/2026-12-25 into swarm/boulders | by hand: terrain-micro/src/talus.rs, terrain/src/gpu.rs |
| ac78b60b2 | 81be9d584 | 23:57 | Merge swarm/mh-5-night (81be9d58: S6 3985988e + night) into swarm/mh-6-camera-night | clean |
| 47947d29c | bb9d61c8a | 23:57 | Merge swarm/camera (bb9d61c8: the new camera is opt-in) into swarm/mh-6-camera-night | by hand: stw/src/main.rs |
| 3f17adfc7 | e72d15709 | 23:57 | Merge origin/swarm/2026-12-25 (e72d1570, sky train) into swarm/one-light | by hand: stw/src/engine.rs |
| 1504e5533 | 1e2b7bcb8 | 00:08 | Merge origin/swarm/2026-12-25 (T6) into swarm/agree-rock | clean |
| a021c38b4 | f63899a70 | 00:08 | Merge swarm/grass (f63899a7) with the swarm tip 1e2b7bcb8 | clean |
| 137f5d7e8 | 1e2b7bcb8 | 00:08 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/one-light | clean |
| cf82d9fca | 1e2b7bcb8 | 00:09 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| f3015e926 | 1e2b7bcb8 | 00:09 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-flowers | clean |
| 2cb285416 | 1e2b7bcb8 | 00:09 | Merge origin/swarm/2026-12-25 (1e2b7bcb, terrain T6) into the foliage train | clean |
| d15c7305b | a78e0b1b4 | 00:13 | Merge swarm/view-ridge-2 (a78e0b1b) into terrain train T8 | clean |
| 721e330ee | 06ffbcb60 | 00:13 | Merge swarm/valley-floor (06ffbcb6) into terrain train T8 | clean |
| 7461c5299 | 1e2b7bcb8 | 00:13 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/hold-gates | clean |
| fd71b706d | 148b2f592 | 00:13 | Merge swarm/audit-materials (148b2f59) into terrain train T8 | clean |
| 2560e98e5 | 1e2b7bcb8 | 00:14 | Merge origin/swarm/2026-12-25 (1e2b7bcb8) | clean |
| 50e6aa2eb | 1e2b7bcb8 | 00:14 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/valley-floor | clean |
| ded96f480 | 1e2b7bcb8 | 00:15 | Merge origin/swarm/2026-12-25 (1e2b7bcb) into season-spring 2de936dd | clean |
| 781ce57d9 | 47947d29c | 00:15 | Merge swarm/mh6 into the sky train (47947d29) | clean |
| 7a3f25993 | 1e2b7bcb8 | 00:15 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/hour-1600 | clean |
| 0b12f7c36 | abcccebf9 | 00:17 | Merge swarm/audit-flowers (abcccebf) into bundle-plants | clean |
| 3f8c16988 | ee437d422 | 00:17 | Merge swarm/wind (ee437d42) into bundle-plants | clean |
| 91fd7df1d | a021c38b4 | 00:17 | Merge grass f63899a7 (ready merge on 1e2b7bcb) into bundle-plants | clean |
| b6ed739c8 | 1e2b7bcb8 | 00:17 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-snow | clean |
| 788068eb8 | a78e0b1b4 | 00:17 | Merge view-ridge-2 a78e0b1b into bundle-conifers (on foliage train F7 e08097b9) | clean |
| 2047b9c7a | 3f458e271 | 00:17 | Merge swarm/audit-snow (3f458e27) into bundle-water | clean |
| f92bd2a01 | 558bfc67f | 00:17 | Merge swarm/water-snow (558bfc67) into bundle-water | clean |
| adac6cb79 | 971349043 | 00:17 | Merge swarm/night (97134904) into bundle-sky | clean |
| 8d86f687c | b30d62b9c | 00:17 | Merge swarm/audit-sky-orbit (b30d62b9) into bundle-sky | clean |
| 600f3ca6e | ded96f480 | 00:18 | Merge swarm/season-spring (ded96f480) into bundle-sky | by hand: stw/src/main.rs |
| 67894391e | 515da9b26 | 00:18 | Merge swarm/light (515da9b2) into bundle-sky | clean |
| c39c74faa | 27ff44d9a | 00:18 | Merge swarm/wetland (27ff44d9, without rivers by default) into bundle-water | by hand: stw/src/engine.rs |
| 1a6f4da74 | 0357bed7d | 00:18 | Merge swarm/agree-rock (0357bed7) into the rock bundle: rock keeps its measured brightness | clean |
| 6010cdf26 | 60351cdfa | 00:18 | Merge swarm/audit-flightcam (60351cdf) into bundle-audits | clean |
| 68d2a2609 | 7a3f25993 | 00:18 | Merge swarm/hour-1600 (7a3f2599) into bundle-audits | clean |
| 8bfb9beb3 | 7461c5299 | 00:18 | Merge swarm/hold-gates (7461c529) into bundle-audits | clean |
| cccc2f956 | 316125457 | 00:18 | Merge swarm/scout-riparian (31612545) into bundle-audits | clean |
| fcdcfc651 | 44878949a | 00:18 | Merge swarm/audit-celestial (44878949) into bundle-audits | clean |
| 6a32be558 | cf82d9fca | 00:18 | Merge commit 'cf82d9fc' into train-sky-s7 | clean |
| 872b6f49e | 73acbb007 | 00:18 | Merge swarm/audit-data (73acbb00) into bundle-audits | by hand: geology/src/lib.rs |
| 9dd2f18b2 | 54d4d0e86 | 00:18 | Merge swarm/fast-post (54d4d0e8) into bundle-audits | by hand: stw/src/engine.rs |
| c61111a65 | 6a32be558 | 00:18 | Merge train-sky-s7 (6a32be55) into bundle-sky | clean |
| 6d5471657 | e08097b99 | 00:19 | Merge swarm/branch into the sky train (origin/swarm/2026-12-25) | clean |
| aa692049e | e08097b99 | 00:19 | Merge remote-tracking branch 'origin/swarm/2026-12-25' into swarm/audit-flowers | clean |
| 05fe2ee7e | 94df50ff7 | 00:18 | Merge swarm/clouds (94df50ff) into bundle-sky | clean |
| c7e80a177 | e08097b99 | 00:20 | Merge origin/swarm/2026-12-25 (e08097b9, foliage F7) into terrain train T8 | clean |
| 84f9d1473 | e08097b99 | 00:22 | Merge origin/swarm/2026-12-25 (e08097b9, foliage train F8) into the rock bundle | clean |
| 48f3e8d0d | e015da663 | 00:24 | Merge swarm/audit-sky-weather (e015da66) into bundle-sky-2 | clean |
| f5f1d4bf8 | 9f67eb88f | 00:24 | Merge swarm/one-light (9f67eb88) into bundle-sky-2 | by hand: stw/shaders/app.slang, water-lakes/shaders/lakes.slang, water-rivers/src/pass.rs |
| 1b883e44b | e08097b99 | 00:25 | Merge origin/swarm/2026-12-25 into swarm/boulders | clean |
| d637e8457 | a435f5362 | 00:27 | Merge swarm/valley-floor (a435f536) into terrain train T8: no flat bands, measured sagebru | clean |
| eafc90ce8 | cf82d9fca | 00:28 | Merge swarm/train-sky-s6 (cf82d9fc, passed) into terrain train T8 | clean |
| b5902565c | cf377fe2c | 00:28 | Merge swarm/audit-snow (cf377fe2: test and lint fixes) into bundle-water | clean |
| 339e4d261 | 0b12f7c36 | 00:28 | Merge bundle-plants 0b12f7c3 (grass, wind, audit-flowers) into bundle-green | clean |
| 92a5787c8 | aa692049e | 00:28 | Merge audit-flowers aa692049 (with the tip) into bundle-green | clean |
| c17c07c3b | 883624edd | 00:29 | Merge aspen 883624ed into bundle-green (last, comes out alone) | clean |
| 4af7986ec | eee74d75c | 00:29 | Merge bundle-rock (eee74d75) into bundle-fixes: rock brightness and edges, alpine island s | clean |
| 5394e5b6c | c39c74faa | 00:29 | Merge bundle-water (c39c74fa) into bundle-fixes: water-snow, audit-snow, wetland | by hand: stw/src/engine.rs |
| 51cbd9394 | cf377fe2c | 00:29 | Merge swarm/audit-snow (cf377fe2) into bundle-fixes | clean |
| cea669916 | ba2e8375d | 00:30 | Merge swarm/boulders (ba2e8375) onto bundle-rock (agree-rock, alpine species) | by hand: geology/shaders/rockface.slang |
| 521029e00 | 6d5471657 | 00:32 | Merge origin/swarm/2026-12-25 (6d547165, sky S6) into terrain train T8 | clean |
| 4a6bde313 | 6d5471657 | 00:36 | Merge the swarm tip 6d547165 (sky S6) into bundle-green | clean |
