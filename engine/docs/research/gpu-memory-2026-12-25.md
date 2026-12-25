# GPU memory by layer, 2026-12-25

Lane `cost-vram`. Question: which layer holds the memory, after one vv009 process was said to need
about 10.1 GB on pod 2 and five views at once ran out of 32 GB. MB here is 2^20 bytes.

Two kinds of number, kept apart: **code** (size worked out from the source, on 40c8a450) and
**measured** (allocator report or `nvidia-smi`).

## Answer so far

- **No stw process seen on pod 3 was near 10 GB.** `nvidia-smi` per process, two looks at other lanes'
  running renders (23:45 and 00:04, RTX 4090, 30 processes, flags and sizes differ, some still
  starting): 145 to 2,766 MB each, most about 2,000 to 2,260. The 10.1 GB was the whole card with other lanes on it,
  as the note in BLOCKS-MAIN.md allowed for. This lane's own run of vv009 alone is **pending**.
- Memory runs out on the pods because many processes share a card: 14 of them held about 23 GB
  at 00:04.
- **A season change in the window holds two engines at once** (`apps/stw/src/main.rs`, the comment at
  `Run::build_engine`: "peak memory is two engines"). That is the case to watch on the 12 GB card,
  not a single view.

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
| lighting-gi | light.horizon_pages | 128 pages of 128 KB | 16.0 | lighting.sun | always |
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

## Measured

**Pending** at the time of writing: `bench/vram.sh` on pod 5 (RTX 3090), all ten review views.

## How to measure

- `STW_GPU_MEM=40` prints the table by layer and the 40 largest allocations at the end of a run
  (scout-streaming). `STW_GPU_MEM_PEAK=12` prints it at every new peak from the start on (this lane).
- `bench/vram.sh NEW_DIR [view ...]` does both for the review set, one process at a time, beside
  `nvidia-smi` for that process alone.
- The report holds names and sizes, not formats: those are in the tables above.
