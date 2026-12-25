# The next water and snow train (branch `swarm/next-water`)

Prepared in the night of 2026-12-25 for the next session: merged, checked, not pushed to the swarm branch. No picture of the merged program exists. Build it, look at it, then push it.

## What is in, in merge order

| lane, commit | what it brings | reviewed |
|---|---|---|
| water-snow 5037dccf | clear creeks, rivers mirror their banks and trees, no rectangles at the river's joints, shade of stones and plants on water, crown snow by the cell's cover | yes, 01:07 |
| river-seam 36a0b0b6 (`mh-6-river-seam`) | the valley river's pools and riffles run on across its joints | yes, look passed for pose bank |
| bundle-snow-2 5c56598b, holds scout-snowwater-snow b9d4b5eb | snow lies by terrain, wind and sun; dust on old snow | yes, twice |
| fast-snow 7927bdda | snow passes skip work whose result is not used | yes |
| audit-season 4297b7b7 | a new cloud hour or snow day is swapped into the running engine; shore plants root at June high water (ADR 0200, Proposed) | yes |
| fu-water d76a7e1b, 3ae40b57, 91121dc9 (picked) | water distance within 32 m searches one cell; snow fields read at the point's own latitude (snow edges move up to 9 m on summits) | yes, these three only |
| wetland 5541247f | cut banks with slumps, riverside stands, tree shadows on banks and reeds, a confined river leans on its bluff | yes, 01:10 |

## Conflicts and how they were solved

- **water-snow, `app.slang`:** its sun block, without the two `over_shrubs` lines that the tip removed on purpose (e49343a00). `rivers.slang`: one line, same code, the tip's comment.
- **fast-snow with water-snow, `snow.slang`:** water-snow's glint formula, fed with fast-snow's `sunSeen` (the same value, read once).
- **fast-snow with snow by terrain:** the dust term reads `pockets` after the cover. fast-snow runs the relief late, but still before that line, wherever there is snow, so the value is there (by reading).
- **audit-season with fast-snow, no conflict mark:** `SnowIce::set_field` now also clears `bed_held`. Without it a camera at rest keeps the snow bed of the old date. Test: `another_date_redraws_the_bed_of_a_still_eye` (needs a GPU).
- **audit-season with snow by terrain, no conflict mark:** the terrain rank field depends on the storm winds of the snow field, but its key held only place and season. A swap within the same 8 days kept the old winds. The winds are in the key now (`LayKey`). No test of its own.
- **audit-season with audit-data, `engine.rs`:** audit-data's `open_region` and `lake_level` (a cut file is an error, a missing one is named) with audit-season's June high water. One rule for the nearest lake month: `data::lake_month`, and its table test moved there. Outside June the raster of the world month is opened once more, only to report a broken one.
- **wetland, `engine.rs`:** the tip's `river_job` block (`data::optional`).
- **The tip's sky train S8 with water-snow, `rivers.slang` and `lakes.slang`:** both changed the light on water. Order now: the sky the terrain leaves and the land's own sun (one-light), then the shade of stones and plants and the roof of leaves (water-snow). `scene_light` replaces `bank_light`. No picture yet of the two together: look at a creek under cliffs, morning and evening.
- Logs and the gallery index: both sides, doubled lines removed.

## Rivers stay off by default

wetland turns them on (55f4170a). That is taken back in 2e763660: with creek stones on, `engine.rs` makes no talus, no scree and no lake rims anywhere (`blocks.is_none()`). The cure is agree-talus 555ffbe6, not merged and not approved. Once it is in: `git revert 2e763660`. Merging wetland again does not bring it back. Water pictures need `--rivers`, and lack talus until then: compare them only with old pictures made with the same flag.

## Plants out of the creeks: one method, the tip's

The fixes train (wetland 27ff44d9) already keeps conifers, broadleaf trees, near shrubs and flowers out of creeks, the river and marsh pools, all through `in_water` in `engine.rs`. canyon clears its own way (flowers and near shrubs in 0bc688d9, conifers inside its belt code), with a second set of hooks in the same places. Nothing of it was merged. Both methods need `--rivers`. Neither covers far shrubs (shader).

## What is out, and why

- **canyon 643bac59, the plant belt:** its approval was withdrawn, no newer one exists, ten files conflict with this branch. With wetland's rule a belt that does not test the ground height for NaN breaks every far broadleaf shadow (`live/NOTE-second-water-to-canyon.txt`); 643bac59 says it tests that, not checked here.
- **fu-water 88e0bb3b** (water keeps off its banks, every creek gets narrower): not approved, waits for one creek pair at 40.629371,-111.739258,75,3, eye 1.5, fov 50.
- **fu-water b4fdcc46, cfa7431b** (creek seat, off by default): reviewer says leave out, worse on lidar creeks.
- **wetland 05e348ab** (fewer dead bulrush stems): newer than the approval.
- **Next in line, approved but not asked for here:** xc-snow-water (pick 9cb1affa, 4f57a107, 6f7d3624, c9985598), audit-lakes 2da2bd5f with 2b3e0688.

## Checks

Pod 4 (RTX PRO 4500), `STW_SKIP_GPU=1`, one crate at a time. The merges were not tested one by one: a first run after fast-snow and one after the fu-water picks were cut off or mixed by linker crashes, so everything was repeated on the joined branch.
- On 8bd03702 (all lanes, tip dce250f4): tests of snow-ice, water-rivers, water-lakes, wetland, flowers, shrubs and stw-app pass; `cargo check` of stw-app (all targets) and stw-bench; clippy clean for the two water crates, snow-ice and wetland.
- render-core: its 7 unit tests pass. `tests/gpu.rs` ended without a message; it needs a graphics card and llvmpipe and ignores `STW_SKIP_GPU`. The branch changes one line there (`derive(Clone)` on `GpuContext`). Not run on the tip for comparison.
- On c2a8f661 (terrain train T11 merged in): stw-app builds in release; tests of stw-app, trees-broadleaf and clouds (unit tests) pass; clippy clean for stw-app; stw-bench checks.
- Nothing is missing against the tip (`git diff --diff-filter=D` is empty); both `tests/handover.rs` and `tools/handover-audit.py` are there.
- Not run: `cargo test --workspace`, the Dive.
@@LATE@@


## Looks still missing

Everything below, old against new on one pod:
- The ten review views. Expected to change: snow (cover, dust, summit edges), blanche (snow; outside June also the shore, up to 0.7 m higher).
- With `--rivers`: creek, drop, trib, jordan, shore, snowhigh of `bench/water_set.sh`; bank, bank2 and creek for the river seam (only the strip at pose bank was ever looked at); the wetland poses, above all the marsh at low sun, which lost its blind pair and was not judged again after the change.
- A turn of the camera at the Jordan: the mirror looks for depth on the screen, so watch the picture's edge.
- The moment of a snow day or cloud hour swap in a running engine.

## Timings still missing

- `water.rivers` is 0.329 ms on the L40S (shared card, 1600 x 900, creek filling the view), 1.57 times the old 0.210. That is above the 1.5 line and needs an exclusive run, then the RTX 4070 SUPER.
- wetland with tree shadow maps: never measured. Before them 0.65 ms at the bank and 1.72 ms in the marsh (RTX 4090, shared).
- Snow by terrain: frame time not measured. The first frame of a scene waits 2.5 to 10 s for its bake on busy pods.
- fast-snow's gain (RTX 3090, shared: cover 0.70 to 0.66 and 0.27 to 0.08 ms) was measured without snow by terrain.
