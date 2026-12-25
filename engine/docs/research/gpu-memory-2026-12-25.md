# GPU memory by layer, 2026-12-25

Lane `cost-vram`. Question: which layer holds the memory, after one vv009 process was said to need
about 10.1 GB on pod 2 and five views at once ran out of 32 GB. MB here is 2^20 bytes.

Two kinds of number, kept apart: **code** (size worked out from the source, on 40c8a450) and
**measured** (allocator report or `nvidia-smi`).

## Answer

- **One view needs 1.9 to 2.4 GB allocated, 2.0 to 2.8 GB by the driver's count, not 10.1 GB.** vv009 alone:
  1,928 MB allocated, 2,334 MB driver peak. All ten review views are under the 7 GB target, before any cut.
- The 10.1 GB in BLOCKS-MAIN.md was the whole card, with up to four lanes on it; its own text calls it an
  upper bound. `nvidia-smi` per process on pod 3 agrees: 145 to 2,766 MB per stw process.
- Why five views at once ran out of 32 GB is not proven: five times 2.8 GB is 14 GB. Other lanes on the
  card are the likely rest; the same failure was seen once on pod 2 (last section of "Cuts").
- Nearly everything is a fixed size: owner, olympus-air, owner-lowsun and blanche all allocate 2,096 MB.
  Only resolution, snow and clouds move the sum.
- **A season change in the window holds two engines at once** (`apps/stw/src/main.rs`, "peak memory is
  two engines"). Estimate, not measured: 4.2 GB allocated at 1080p, up to 4.9 GB with the start-up peak. This is the case to watch on
  the 12 GB card, not a single view.

## Measured: the state before the cuts

Pod 7 (RTX PRO 4500 Blackwell, shared), one process at a time, `bench/vram.sh`, 120 warm-up frames. Binary:
a copy of swarm/haze-b2's (contains 1e2b7bcb8), so not exactly the swarm branch. All exits 0.

| view | allocated MB | reserved MB | driver peak MB |
|---|---|---|---|
| vv001 | 2,446 | 2,896 | 2,782 |
| snow | 2,158 | 2,640 | 2,530 |
| vv009 | 1,928 | 2,432 | 2,334 |
| owner | 2,096 | 2,400 | 2,274 |
| olympus-air | 2,096 | 2,400 | 2,274 |
| blanche | 2,096 | 2,400 | 2,274 |
| owner-lowsun | 2,096 | 2,384 | 2,246 |
| valley-trees | 2,094 | 2,384 | 2,242 |
| owner-ground | 2,093 | 2,384 | 2,242 |
| vv014 | 1,890 | 2,128 | 2,014 |

Limits of these numbers: allocated and reserved are read at the end of the run; the start-up peak is seen only by
`nvidia-smi` samples and may be missed between two of them. Pod 7 has no v6 data: with the orbit albedo set
add about 154 MB. vv009, vv001 and vv014 run without the clouds layer (their tables have no clouds row).

By layer, MB allocated:

| layer | olympus-air | vv009 | vv001 | largest parts |
|---|---|---|---|---|
| terrain | 483 | 491 | 527 | pages 144.5, vertices 121.5, albedo 63.8, ntiles 34, slots 22 |
| trees_conifer | 330 | 336 | 360 | eco2 85.0, shoots.shoots 78.6, tree map 2 x 53.1, wood 26.5 |
| trees_broadleaf | 227 | 233 | 257 | leaves 84.9, vertices 34.3, far_shadow 32 |
| clouds | 158 | none | none | columns 67.5, clipmap 32 |
| geology | 116 | 130 | 191 | rock_masks 54.3, rock_cells 19.6, three screen targets |
| shrubs | 106 | 111 | 135 | eco2 85.0, screen target |
| terrain_micro | 105 | 105 | 105 | talus_blocks 60, talus_verts 28.5, talus_sun 16 |
| app | 68 | 76 | 112 | alpine_field 42.7, offscreen, surface_ldr, readback |
| flowers | 61 | none | none | vertices 30.8, indices 17.4 |
| water_lakes | 59 | 65 | 89 | ridge, coverage 18.4, mirror 12 |
| lighting | 57 | 57 | 57 | horizon.pages 54.2 |
| materials | 56 | 67 | 116 | two screen targets, land_cover 19.1 |
| grass | 56 | none | none | clumps 32, surface |
| stw (transients) | 51 | 68 | 140 | pooled screen targets |
| vis | 37 | 49 | 104 | buffer (unused), depth, motion, material_id (unused) |
| render, light, color | 92 | 118 | 227 | TAA history, light.local, light.horizon_pages 16, color.hdr |

The table from the code below agrees with the report on the buffers. It missed eco2, shoots.shoots, rock_masks and
talus_verts, which are sized by data. Real screen targets are up to about 7% larger (driver alignment).

Largest waste found and not cut here: **`eco2` is there twice** (85.0 MB each): trees-conifer's `Stand::new` and shrubs
both call `GpuField::build` on the same community field and upload the result. One shared set saves 85 MB and one build
at start-up. It needs a handle passed between two layers whose files many lanes are changing tonight.

## Table from the code

Full-screen targets are given for 1920x1080 (owner, olympus-air) and 1920x1440 (vv009). All have one
mip level unless noted.

### Fixed size, not dependent on the view

| Layer | Resource | Format, size | MB (code) | Read by | When |
|---|---|---|---|---|---|
| terrain | terrain.pages | 16,384 pages x 9,248 B | 144.5 | terrain.generate, page_bounds | always |
| terrain | terrain.vertices | 131,072 clusters x 81 x 12 B | 121.5 | terrain.draw_forward | always |
| terrain | terrain.albedo | Rgba8UnormSrgb, 60 x 60 tiles of 68 (3,583 pages) | 63.5 | terrain.draw_forward | with albedo |
| terrain | same with the orbit set v6 | 111 x 111 tiles (12,189 pages) | 217.3 | same | v6 installed |
| terrain | terrain.ntiles | Rg8Unorm 4224 x 4224 | 34.0 | terrain.draw_forward | always |
| terrain | terrain.page_bounds | 16,384 x 1,280 B | 20.0 | terrain.select | always |
| terrain | terrain.sel_edits | 131,072 x 64 B | 8.0 | terrain.select | always |
| terrain | terrain.leaves, slots, lists, child, instances, readback ring | | about 20 | terrain passes | always |
| lighting-gi | lighting.horizon.pages | 6,144 pages x 9,248 B | 54.2 | horizon generator, lighting.sun near march | always |
| lighting-gi | light.horizon_pages (its label still says stand-in, it is the real output) | 128 pages of 128 KB | 16.0 | lighting.sun | always |
| trees-conifer | trees_conifer.stand.trees | 2 buffers of 8 B x (2560^2 + 640^2) | 106.3 | trees_conifer.stand | near conifers |
| trees-conifer | trees_conifer.shoots.instances | 262,144 x 64 B | 16.0 | trees_conifer.shoots | near conifers |
| trees-broadleaf | trees_broadleaf.leaves | 4.9 to 5.4 M x 16 B (count: cost-broadleaf) | 75 to 82 | leaf vertex shader | --trees |
| trees-broadleaf | vertices and indices | (count: cost-broadleaf) | 39 to 52 | bark and leaf draws | --trees |
| trees-broadleaf | trees_broadleaf.far_shadow | Rg16Float 2048^2 x 2 layers | 32.0 | app.surface_resolve | --trees |
| trees-broadleaf | trees_broadleaf.sun_depth | Depth32Float 2048^2 | 16.0 | resolve, tree passes | --trees |
| trees-broadleaf | trees_broadleaf.instances | 524,288 x 32 B | 16.0 | draws (a grove used 176,000) | --trees |
| clouds | clouds.columns | Rgba16Float 1440 x 721 x 8 | 63.4 | clouds.march, bake, shadow | --clouds |
| clouds | clouds.clipmap | Rgba16Float 256 x 256 x 64 | 32.0 | clouds.march | --clouds |
| clouds | clouds.noise | Rgba8Unorm 128^3 | 8.0 | clouds.march, bake | --clouds |
| terrain-micro | talus blocks | 20,480 pages x 64 x 48 B | 60.0 | terrain_micro.talus | --rock |
| terrain-micro | terrain_micro.talus_sun | Depth32Float 2048^2 | 16.0 | resolve | --rock |
| app | app.alpine_field | Rgba8Unorm 2048^2 x 2, 6 mips | 42.7 | app.surface_resolve | always |
| grass | grass.clumps | 4 x 262,144 x 32 B | 32.0 | grass.draw | --grass |
| flowers | flowers.plants | 131,072 x 48 B | 6.0 | flowers.cull | --grass |
| wetland | wetland.plants | 400,000 x 32 B | 12.2 | wetland.plants | --rivers |
| water-lakes | water_lakes.mirror | Rgba16Float 2048 x 384 x 2 | 12.0 | water.surface | lakes |
| water-lakes | water.cascades | Rgba16Float 256^2 x 6 | 3.0 | water.surface | lakes |
| materials | materials.ground | R32Float 512^2 x 2 | 2.0 | materials.detail | always |

### Full-screen targets

| Resource | Format | 1080p | vv009 | Read by |
|---|---|---|---|---|
| vis.buffer | 8 B per pixel | 15.8 | 21.1 | **nothing in the app** |
| vis.material_id | R16Uint | 4.0 | 5.3 | **nothing in the app** |
| vis.depth | Depth32Float | 7.9 | 10.5 | almost every pass |
| terrain.depth, terrain.color, app.surface_ldr, terrain.normal | 4 B each | 31.6 | 42.2 | bridge, resolve, materials |
| color.hdr | Rgba16Float | 15.8 | 21.1 | atmosphere, clouds, water, camera |
| vis.motion | Rg16Float | 7.9 | 10.5 | render.taau |
| render.taau.history0, 1 | Rgba16Float | 31.6 | 42.2 | render.taau |
| materials.albedo, materials.normal | Rgba16Float | 31.6 | 42.2 | app.surface_resolve |
| geology.rock_albedo, geology.rock_normal | Rgba16Float | 31.6 | 42.2 | app.surface_resolve |
| geology.rock | Rgba8Unorm | 7.9 | 10.5 | resolve, stand, shrubs |
| trees_broadleaf.surface, trees_conifer.stand, shrubs.surface, grass.surface | Rgba16Float | 63.3 | 84.4 | app.surface_resolve |
| snow_ice.surface, snow_ice.ground | Rgba16Float | 31.6 | 42.2 | resolve, stand (only with --snow) |
| wetland.albedo, normal, depth | Rgba16Float x 2, R32Float | 39.6 | 52.7 | wetland.ground (only with --rivers) |
| water_lakes.ridge | Rgba16Float | 15.8 | 21.1 | water.surface (lakes) |
| clouds at half resolution (6 targets, 2 histories) | Rgba16Float, Rgba32Float, R32Float | about 26 | about 34 | clouds passes |
| transients (light.*, camera_optics.*, lake scene) | pooled by the frame graph | | | see the measured table |
| color.display | Rgba8Unorm | 7.9 | 10.5 | app.present |

## Cuts on this branch

One switch for before and after in one binary: `STW_VRAM_CUTS=0` is the old way (cuts 1 and 2; cut 3 has
no switch, its old size is known).

1. **Allocator blocks of 8 to 64 MB instead of 128 to 256** (`render-core/src/context.rs`). wgpu's default
   leaves the free ends of large blocks unused: scout-streaming measured 1,569 MB allocated and
   1,888 MB reserved. Larger resources get their own allocation either way.
2. **`vis.buffer` and `vis.material_id` are no longer created by the app**: 19.8 MB at 1080p, 26.4 at vv009.
   No layer draws through them. `lighting.sky` names `vis.buffer` in its declaration but is a stub.
3. **One conifer tree map instead of two**: 53.1 MB. The second exists only while a new map is being
   uploaded (50 frames), then the old one is dropped.

### Effect, measured on vv009 only

Pod 2 (RTX PRO 4500 Blackwell, shared, card nearly full), one binary, `STW_VRAM_CUTS=0` against default:

| run | allocated, end | reserved, end | reserved, highest printed or seen | driver peak |
|---|---|---|---|---|
| old | 1,844 | 2,128 | 2,752 | 1,982 |
| old, second run | 1,844 | 2,128 | 2,784 | 2,014 |
| new | 1,817 | 1,996 | 2,568 | 1,989 |

- **The driver shows no saving** (1,989 against 1,982 and 2,014). In the allocator's own count cuts 1 and 2 give 27 MB
  allocated and 132 MB reserved. A possible reason, not checked: reserved also counts upload blocks in system memory.
- Cut 3 is in both runs (it has no switch): the table shows one tree map of 53.1 MB where pod 7's older binary has two.
  Its effect on the driver's count was not measured, nor was the moment when a second map is uploaded.
- Picture: old against new differs by mean 0.195 and at most 14 levels; two old runs differ by mean 0.185 and at most 30.
  So no difference beyond noise, in this one view. The other nine were not compared.
- Frame time with small allocator blocks was not measured.

**Start-up needs more than the settled frame.** The watcher saw 2,752 to 2,784 MB reserved while vv009 loaded, against
2,128 at the end, so the end-of-run numbers in the first table understate the peak. Still far below 7 GB. For the season
change this gives a rough upper estimate of 2,128 + 2,784 = 4.9 GB reserved, not measured.

**Why the pods run out:** a third run failed with Out of Memory while it held only 1,468 MB itself; right after it the
card showed 31,961 of 32,623 MB in use. The other processes filled it, not this one.

## How to measure

- `STW_GPU_MEM=40` prints the table by layer and the 40 largest allocations at the end of a run
  (scout-streaming). `STW_GPU_MEM_PEAK=12` prints it at every new peak from the start on (this lane).
- `bench/vram.sh NEW_DIR [view ...]` does both for the review set, one process at a time, beside
  `nvidia-smi` for that process alone.
- The report holds names and sizes, not formats: those are in the tables above.
