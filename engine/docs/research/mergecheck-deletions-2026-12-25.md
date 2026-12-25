# Which files did merges and branches delete? (2026-12-25)

Lane `mergecheck-ground`, round 2, all areas. A deletion that comes with a merge leaves no conflict mark, so it is easy to miss. Checked with git and by reading. Nothing was built.

## Result

Three files were lost against their owner's will, and the swarm branch has them again since 7069f21e1 (terrain train T9). Every other deletion of a code file, script or document was meant by its lane. The larger risk is work that a commit took out on purpose: merging it again does not bring it back.

## Lost and restored

| File | Deleted in | Owner |
|---|---|---|
| `layers/trees-conifer/stand/tests/handover.rs` | 1c2bbf135 (plant-shadows, 23:05) | audit-continuity |
| `tools/handover-audit.py` | 1c2bbf135 | audit-continuity |
| `layers/shrubs/tests/handover.rs` | 3b49e1038 (plant-shadows' merge, 23:25) | audit-continuity |

Restore in any branch, from the repository root:

```sh
git checkout 7069f21e1 -- engine/layers/trees-conifer/stand/tests/handover.rs engine/layers/shrubs/tests/handover.rs engine/tools/handover-audit.py
```

At 01:04 they still vanished when e370918d5 (old water-snow), wetland 9f2898383 or water-snow-b2 66aed12ae was merged into bundle-green-3, bundle-sky-c, sage or shrubs. A branch that holds 7069f21e1 is safe, and merging the tip afterwards brings them back.

## Taken out on purpose: undo first, then merge

Git counts the work as merged, so merging the same commit again brings back nothing. Tried on loose git objects: after the undo each line was there.

| Work | Taken out by | Lines a plain merge loses | Run before the merge |
|---|---|---|---|
| clouds (f2446f23, 67c6cbc5 and later) | 24850d018, in mx-build | 823 | `git revert --no-edit 24850d018` (gallery index conflicts) |
| agree-talus, agree-rock | 5224e7812, in bundle-fixes and train T11 | 237 and 7 | `git revert --no-edit 5224e7812` |
| scout-snowwater 42584802f (snow lay field) | cebe5e875, in the swarm branch | 545 | `git revert --no-edit cebe5e875` |
| flowers, old commit 43c07f4f | e08097b99, in the swarm branch | 51 | `git revert --no-edit e08097b99` |

Not needed for the 01:04 tips of flowers, ship-snow, scout-snowwater-snow and water-snow-b2: they put the work back themselves, and an undo first only makes conflicts. col-herbs holds the flowers work in the lane's newer form.

To take work out so that this cannot happen, leave the merge out and build the train again without it.

## Deleted on purpose, no repair

| File | Commit | Why |
|---|---|---|
| `apps/stw/shaders/terrain_shade.slang` | 75e8050e9 (one-light; bundle-sky-2, bundle-sky-f) | moved to `lighting-gi/shaders/one_light.slang`, unchanged by the move |
| `atmosphere/tools/reference/scattering_band.py` | d4372d813 (sky-four-bands) | the four bands replace it; ADR 0022, the atmosphere README and task 0014 still name it |
| `apps/stw/src/wind.rs`, `weather/shaders/crown.slang` | ca733f9e0, ab8536f5f, again e1d1dc6d9 | `layers/wind` replaces them; a merge had brought them back into weather |
| `geology/src/talus.rs`, `geology/shaders/talus.slang` | 4a7b6cb39 | the blocks belong to terrain-micro |
| `geology/tests/rockface_gpu.rs`, `geology/shaders/rockface_check.slang` | 363241505 (slopes), 3e671cc24 (cliffs), bc78f2ca8 (mh-4-cliffs) | terrain-b's, left to its branch; merging these lanes does not take them from the tip |
| `geology/tools/agree_rock.py`, `agree_ground.py` | 5224e7812 | came with agree-rock |
| 9 clouds files and scripts, `pipeline/clouds/orography.py`, ADR 0098 | 24850d018 | came with clouds |
| `snow-ice/src/lay.rs` | cebe5e875 | handed over separately |
| `trees-broadleaf/shaders/leaf_outline.slang` | 9d9d53ac0 | the shared leaf outline replaces it |
| `docs/decisions/0131-one-litter-system.md` | 590629893 | renumbered to 0147 |
| `render-core/src/background.rs`, `materials/src/ground.rs` | d97be1aa2, d6ee1d940 | the lanes' own thread code, replaced |
| `bench/light_black.sh`, `light_hz.sh`, `light_iso3.sh`, `skyline_all.sh`, `paths/shrubs.path.toml`, `shrubs/tools/band_to_rgb.py`, `terrain/tools/drainage_mean.rs`, `terrain-micro/tools/deposit_loop.sh`, `geology/tools/variants.sh` | c33d651f9, a1c7bd9f8, c73bb200e, 74892b650, c1b5e5285, 408c1c53e, 18945d594, a6fe17a59 | the lanes' own trial scripts |
| `.orig`, `.rej`, `penstemon_paintbrush.patch.txt`, `walk_tmp.txt` | several | leftovers |

Pictures were deleted only by the lane that made them, by a branch that leaves another lane's pictures to it, or with work that was taken out.

## Trains and bundles in ground, rock, water and snow

| Commit | What | Result |
|---|---|---|
| 7069f21e1 | terrain train T9 (view-olympus-2, F8, bundle-docs-2) | clean, no approved line missing |
| 4361d187b | foliage train F9 | takes no file away |
| 2b1dcf9b8, 2a5f9d76e | bundle-fixes without agree-rock | clean; hand work in `engine.rs`, `alpine.rs` and `ecology/Cargo.toml` is right |
| 5d9e9faa3, 09622c4a8 | terrain train T11 (bundle-fixes, F9, slopes 8122324c2) | clean; slopes' ground between rocks taken whole in `app.slang` |
| 733383bee | bundle-snow | clean, `lay.rs` is there |
| acd9501cc | bundle-sky-f | takes only `terrain_shade.slang`, on purpose |
| 9593b6c34 | swarm branch at 01:24 (T11 with sky train S8) | clean, no approved line missing, handover files there |
| 8a17a9bef | next foliage train on 9593b6c34 | clean |
| 5c771d3df | bundle-snow with the sky train | clean, `lay.rs` is there |
| b5bfdd451 | cliffs into mx-build-2 | wall blocks taken whole in `rockface.slang`, `g / gl` stays |

## Method and limits

1. All plain commits and 1226 merges between 34c4f8f80 and 00:56, from every branch: deleted files, against both parents and against git's own merge.
2. 975 branch tips, and each commit named in `merge/approved`, `merge/ready` and `merge/PILE.md`, trial-merged with 7069f21e1 (`git merge-tree`): which files of the tip vanish. Waiting bundles were also tried in pairs.
3. The owner was judged from the commit that made the file and the title of the one that deleted it.

Not covered: functions deleted inside files (mergecheck-plants), renamed files whose content changed, and anything pushed later than the commits named here.

## Last scan, 01:24

All branches again, against 9593b6c34: only sky-four-bands still takes a file away (`scattering_band.py`, see above). Files deleted since 01:07 were deleted by their own lanes. The undo commits for agree-rock (5224e7812), the snow lay field (cebe5e875) and the old flowers commit (e08097b99) are now needed on the swarm branch itself, because all three take-outs are in it. The clouds take-out is not.
