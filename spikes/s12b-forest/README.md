# Spike S12b: forest renderer cost, stand-level coverage, pop-free fades

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s12b-forest-cost-and-stand-volume.md](../../tasks/spikes/s12b-forest-cost-and-stand-volume.md). Starting point: [S12](../s12-forest/README.md). This directory began as a copy of `spikes/s12-forest` at commit 11c7971, so S12 stays reproducible as it was. Every attempt is one line in [experiments.jsonl](experiments.jsonl).

(results pending)

## What was built (on top of S12)

All of it lives in one compute shader ([src/forest.wgsl](src/forest.wgsl)), like S12. New paths are opt-in flags, so the S12 path (`eng_main`) still runs unchanged for A/B.

- **`prof` command** (b00): median GPU time of N timed frames per distance with one pass disabled per config (diagnostic flags: no sun cone, no sky cones, no volume march, no primary geometry, no contact ray). Output: `$STW_DATA/spikes/s12b/prof.jsonl`. Env: `S12_PROF_N`, `S12_PROF_D`, `S12_PROF_CFG`.
- **Light atlas** (`--latlas`, b01 and b06): `light_main` bakes, for every voxel of every variant's volume at mips 1 to 5, the stand-context sun transmittance and sky visibility using the same cone traces S12 ran per pixel, averaged over placements of that variant inside the hashed stand. It is a bake of visibility for one sun direction (the sky term is sun independent), stored as Rg16Float (sky, mean sun) plus two Rgba16Float textures with the sun transmittance for 8 local sun azimuths. Own-tree self-shadowing depends on where the sun sits relative to the tree's random rotation, so the first version (one value averaged over rotations, b01) lost the sun side and shade side of each crown; b06 adds the azimuth bins. Re-baked when the sun moves (2 to 5 s for 9 variants on the reference GPU in this spike; an engine would update it incrementally).
- **`eng2_main`** (flag 2048, selected with `--latlas`): lighting per volume sample read from the atlas (no opacity bins, no per-pixel cones), geometry hits lit from their own tree's atlas after the contact ray, up to 3 geometry layers composited in depth order with the volume march so fading needles can be partly transparent. The ground keeps its per-pixel sun cone (sunlit visible ground, the J term).
- **Ground sky as a stand mean** (`--gsky`, b04): `gsky_main` averages sky visibility over 4,096 hashed ground points once per bake; ground pixels read it instead of tracing 4 sky cones.
- **Stand coverage fit, kstand** (b03): one sigma scale per (mip, view-zenith bin), fitted by bisection so an orthographic tile of V trees covers what the same tile of G0 needles covers. Stored in `kstand-v1.bin`, applied in `tree_sigma` (camera and shadow rays). `S12_NOKST=1` disables it.
- **Empty-space skipping** (`--skip`, b05): coarse-mip probe per empty sample per candidate tree, jump to the exit of an empty 0.8 m voxel.
- **Per-element fades** (`--fade w`, `--awiden`, b07): elements crossing a hash-thinning threshold fade over a hash window of width w instead of switching; with `--awiden` survivors keep their coarse width and carry the removed area as opacity (true alpha) instead of being widened geometrically.
- **eng2 calibration bake** (`S12B_FTAB=ftab-b2.bin`): S12's F table and V calibration re-baked with the eng2 shading, light atlas re-baked per bake sun direction.
- **Pop with resolved frames** (`pop --pspp K`): each frame of the approach is the average of K jittered sub-frames, the image a TAA-resolved engine would show.
