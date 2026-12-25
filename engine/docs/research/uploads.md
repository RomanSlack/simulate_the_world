# What is sent to the graphics card while flying

Lane fast-upload, 2026-12-25. Base 40c8a450f. **Read** in the code and **calculated** from buffer sizes and trigger distances; no path here was timed. 1000 mph is 447 m/s, 4.5 m a frame at 100 FPS. "Largest" is the most one frame can send. All writes are made on the main thread; "worker" says where the data is made.

wgpu 31 gives every `queue.write_buffer` and `write_texture` a staging buffer of its own, so the number of writes counts as well as the bytes.

| Path | Standing | Moving | Largest frame | Cap per frame | Made on | State |
|---|---|---|---|---|---|---|
| Alpine anchor (`apps/stw/src/alpine.rs`) | 0 | 44.7 MB each 1/40 degree (2.1 to 2.8 km): about every 5 s at 1000 mph | was 44.7 MB, now 1.05 MB; 44.7 MB at the first anchor | 1 MiB | worker | capped here |
| Horizon data pages (`horizon_gpu.rs`) | 0 | 9.3 KB a page | was 0.97 MB in about 99 writes (table sent whole, twice), now 0.45 MB and at most 8 KB of table in one write; first flush also the table, 0.26 MB | 48 pages | main | capped here; a full pool no longer forgets all 6,144 pages |
| Loose rock blocks (`talus_pass.rs`, branch `boulders`) | 0 | up to 96 KB a tile | was 9.4 MB in about 3,000 writes, now 0.79 MB | 256 pages | worker | capped on `swarm/fast-upload-talus` |
| Loose rock page offsets | up to 320 KB | same | 320 KB | pool size | main | lane cost-boulders |
| Terrain height pages (`gpu.rs`) | 0 | 9.2 KB a page | 2.4 MB, one write | 256 pages (`--page-uploads`) | worker | capped before |
| Terrain page table (`gpu_select.rs`) | 0 | 128 B a page | was 2.1 MB when 3/4 full of removed entries, about every 8,000 page changes; now a few entries a page | follows the page cap | main | fixed here |
| Terrain selection edits | small | 64 B each | 8.4 MB: `MAX_EDITS` is an assert, a frame above it stops the program | none | main | open: lanes fast-pages, fast-terrain-gen |
| Conifer stand map | 0 | 2 x 53 MB for a new place | 1.06 MB; the first place whole | 1/50 of the map | worker | capped before |
| Conifer shoots, instances | 64 B each, every frame | same | 16.8 MB (262,144) | buffer size | main | open: lane cost-shoots |
| Broadleaf instances | 32 B each, every frame | same | 16.8 MB (524,288) | buffer size | main | open: lane cost-broadleaf |
| Near shrubs | about 2.4 MB, every frame | same | about 2.4 MB (36,864) | buffer size | worker | open; live runs also wait on the worker after 8 frames, and on a jump over 96 m |
| Flowers | 0 | 7.1 MB a snap | 7.1 MB | none | worker | open: lane fast-flowers |
| Wetland plants | 0 | 12.8 MB each 4 m: every frame at 1000 mph if the worker kept up | 12.8 MB (400,000) | none | worker | open: lane audit-wetland; beyond 40 m the main thread waits for the worker |
| Grass windows | 0 | about 1.6 MB a new anchor, normals 1 MB | about 2.6 MB | none | worker | open: lane cost-grass-draw |
| Lake fetch map | 0 | about 2.4 MB each 6 min of world time or new set of lakes | 2.4 MB | none | worker | open: lane cost-water |
| Lake mirror | 0 | 6.3 MB and 0.5 MB of shore when the mirror point moves | 6.8 MB | none | worker | open: lane cost-water |
| Steppe ground grids | 0 | one write per run of a row | size not read | none | main | open: lane cost-steppe; the fill takes 420 to 598 ms at a start |
| Runoff | 0 | 75 KB a step in a rain event | 75 KB | grid size | main | small |
| Material page table | every frame, only with `--materials pvt` | same | not read | table size | main | not the default |
| Season reload | 0 | on a date change | not read | none | main | lane audit-season |

## What waits, and for how long

- **Alpine:** the old anchor is drawn until the last byte of the next one is there, then one copy on the card changes over: 43 frames after the bake. Runs without a window take it in one frame. The bake itself still runs on a thread there too, so a still after a jump needs enough `--warm` for the bake.
- **Horizon pages:** a page asked for in this frame is never given away; the others go in the order of the last frame they were asked for. What does not fit waits, nearest first, and the light keeps the coarser level until then.
- **Loose rock (branch `swarm/fast-upload-talus`):** tiles go in the order of their place in the wanted list. One that leaves the view while it waits is dropped and asked for again. The whole pool passes in 80 frames. Runs without a window take everything at once in key order, so stills do not depend on timing.

## Waits of the main thread for the card

`graph.run_frame` waits only when all frames in flight are used. The read-backs of terrain, exposure, sky light and materials are polled and never waited for. `wait_indefinitely` is left in tools, captures and the scene preload.

## Switches

`STW_UPLOAD_PACE=0` (alpine, loose rock), `STW_HZ_POOL=0` (horizon pages) and `STW_PAGE_TABLE_GAPS=0` (terrain page table) bring back the old ways.

## Measured

RTX 3090, shared with other work, 1280x720, terrain only, base 40c8a450f.

- **No time saved in normal flight.** `stress-1000mph-100m-glo30`, frames 1300 to 2300, five interleaved pairs: CPU that the 39 frames with horizon uploads cost above the others, median 0.37 ms new and 0.45 ms old; single pairs go both ways. At most 21 pages a frame arrive there and the pool never fills, so the caps are not reached. They bound the worst frame.
- **The large stalls are not uploads.** East over the Cottonwoods at 1000 mph the main thread stood still for 0.55 to 0.82 s at each new alpine anchor (frames 349, 821, 1294), with the old and the new upload. All of it was in terrain's job setup, 16 to 54 small jobs: they ran in rayon's shared pool, which the bake of the anchor had filled. `frame_pool()` (terrain-0048) ends it: with it, job setup took at most 16 ms in two flights of the same path. One frame of 450 to 585 ms is left, with `lut_recomputes` 1 and in no sub-timer. Suspected, not proven: `sun_by_height` in atmosphere, a `par_iter` on the shared pool on the main thread. **Rule: nothing on the main thread may use the shared pool**, not even an empty `par_iter`.
