# ADR 0024: Temporal anti-aliasing now: rotation jitter, camera-motion reprojection, `vis.motion` later

**Status:** Proposed
**Date:** 2026-12-11
**Affects:** render-core (owner of `render.taau`), apps/stw, core-coords (jitter in the camera contract, later), every layer that rasterizes into `vis.depth` (terrain, trees-broadleaf, grass, terrain-micro), clouds and atmosphere (sky pixels), bench (determinism), ADR 0010 (resolved frames)

## Context

The engine has **no anti-aliasing of any kind**. `render.taau` has been an empty placeholder slot since render-core-0009, nothing writes `vis.motion`, and the frame uniforms carry no jitter (ARCHITECTURE section 6 planned all three). At 1 sample per pixel, grass blades, tree leaves, distant rock and terrain silhouettes alias. Wind and camera motion turn that aliasing into flicker. The owner's report on the live Valley View (2026-12-11): "the grass is flickering like crazy", "tons of visual bugs when I move the camera around".

Measured with the offscreen live replay (valley-view-0002, `apps/stw/scripts/flicker.txt`, owner's full flags, RTX 4070 SUPER, 1920x1080, recorded at 60 fps with near-lossless x264 CRF 10). The metric is the mean absolute frame-to-frame luma change of the ground band (bottom 40% of the frame), in 8-bit levels. It is computed by `out/live1/flicker.py`, to be moved into bench:

| Window | no AA | this ADR's TAA |
|---|---|---|
| standing still (wind only) | 14.3 | **2.2** |
| turning 30 deg/s | 53.4 | **20.7** |
| walking 1.4 m/s | 40.9 | **13.3** |

`app.taa` costs 0.12 ms p50 and 0.42 ms p99 of GPU time (shared GPU lock, desktop in use). The budget is 0.3 ms (ARCHITECTURE 6: TAAU's share of post 0.7).

## Decision

1. **TAA is on in the live Valley View profile now** (`--stand` in the window or in an input-script replay; `--taa on|off` overrides). It is off by default everywhere else, so headless stills, `bench det`, `orbit_shots_check` and the Dive's golden images are unchanged. Turning it on for gated frames needs a bench decision, because those frames then depend on frame history (see 5).
2. **Jitter is a camera rotation**, not a projection offset. Each frame the app turns the camera by a Halton(2, 3) sub-pixel offset (8-frame cycle) before handing it to any layer. A pure rotation is a homography: the jittered image position of any view direction is exact, whatever its depth. So every layer gets jitter through the camera it already takes, with **no contract change**: terrain, trees, grass, sky, clouds, celestial and lighting all draw with the same jittered camera. Cost: terrain selection and CPU culling see a camera turned by at most half a pixel (about 0.01 deg at 40 deg FOV).
3. **Reprojection uses camera motion from depth.** For each output pixel, the TAA pass projects its view direction into the jittered frame to find the current sample. It reads the nearest depth of the 3 x 3 around it, moves that point by the camera translation, and projects it with last frame's unjittered view-projection. Sky pixels (depth 0) reproject as directions. The rest is standard: a Blackman-Harris 3 x 3 current sample, Catmull-Rom history, variance clipping in YCoCg on luma-weighted colour, a current-frame weight of 0.1 rising to 0.4 with pixel speed, luma-weighted blending, and a history reset on the first frame and on teleports (more than 1 km per frame). All 4 channels are resolved, so the `color.hdr` alpha reserved by ADR 0013 survives.
4. **`vis.motion` (Rg16Float, already in ARCHITECTURE 6) is the next step, not a prerequisite.** Camera-motion reprojection is exact for static geometry. Today the only moving geometry is grass and tree wind sway: centimetres per frame, within the variance clip, and mostly sub-pixel beyond 10 m. When a layer's own motion exceeds about 1 px per frame (plant-motion, water, flying objects), that layer writes `vis.motion` (screen-space delta to last frame, pixels) for its pixels. The TAA pass then uses it where written and camera motion elsewhere. Writers: terrain (never needs it: static), trees-broadleaf and grass (wind, once plant-motion lands), water, clouds (own temporal reuse; their composite stays before TAA). render-core owns the format and the clear value (0 = camera motion only).
5. **Determinism.** The jitter sequence is a pure function of the frame index, so a replay with the same frame count is reproducible on one machine. TAA history still makes a frame depend on earlier frames, so ADR 0010 rule 7 (gated frames are history-free) holds only with TAA off. The bench keeps gating single-sample frames and ADR 0010's resolved frames (K jittered renders averaged) until the bench owner decides otherwise.
6. **Ownership.** `app.taa` in apps/stw is a stand-in in the `render.taau` slot, like `app.surface_resolve` for the material resolve. render-core moves it into the layer as `render.taau`, with upscaling (`render_scale` below 1) as a later step. Jitter moves into the core-coords camera contract (a `jitter_px` that `view_proj_rte_f64` applies) only if a layer needs the unjittered camera separately (for example, selection that must not see the jitter).

## Update (render-core-0012, 2026-12-11)

- **Moved.** `app.taa` is now `render.taau` in render-core (`layers/render-core/src/taau.rs`, `shaders/taau.slang`), unchanged in behaviour: same shader, jitter (`stw_render_core::taau::taa_jitter`) and parameters (`TaauParams`). The pass takes the colour resource as an argument and writes it back in place, so apps/stw only constructs it and writes the parameters each frame. The pass is identical within run-to-run noise: a TAA-on still differs from the pre-move build by 0.82 levels mean and 20 max, while two runs of the same build differ by 2.5 mean and 34 max (exposure and readback latency).
- **Metric.** The d1/d2 frame-difference metrics above rank AA wrongly on a walk: they count real image motion, and a 16-spp truth (each frame rendered 16 times with time frozen and Halton jitter, averaged in linear light, `STW_REF_SPP=16`) scores d2 14.2 while TAA scores 10.5, so a lower d2 can mean blur. The score is **tflick**, the mean |(f_t - f_t-1) - (truth_t - truth_t-1)| on the ground band (`apps/stw/tools/flicker_vs_ref.py`). Valley-walk frames 300:450, 1080p, grass: no AA 30.8, TAA 12.8.
- **Findings that shape the next step.** The reprojection is accurate: TAA with clipping disabled has the lowest error against truth. The interactive controller's own frame sequence (replayed from `STW_POSE_LOG`) shows the same 58 to 60% removal as the bench path. Weight, clip-width and anti-flicker-feedback changes are flat or worse on tflick. The per-frame signal is the lever: grass's footprint prefilter (`STW_GRASS_AA=1`) takes TAA's tflick from 12.8 to 9.2 and no-AA's from 30.8 to 14.3.
- **`vis.motion` stays deferred** until a measured case. Grass in wind with TAA is already at bare-terrain level standing still (grass-0002 data), so sway motion vectors cannot recover much of the walking residual.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| MSAA | No help for shading aliasing or alpha-tested blades. Costs 4x depth and colour on every raster pass (terrain, trees, grass), and the passes that write through compute (resolve, composite) need per-sample shading. Later for grass coverage alone (alpha-to-coverage) if TAA ghosting on blades proves a problem. |
| Spatial post AA (FXAA, SMAA 1x) | Smooths edges in one frame but cannot stop sub-pixel blades flickering (the owner's complaint). Measured flicker is temporal. |
| Projection-offset jitter through a new core-coords field | The textbook way, but every constructor of `core_coords::CameraState` changes (terrain, flight-camera, bench, examples). Rotation jitter gives the same result now with zero contract change. Revisit when upscaling needs exact per-sample offsets in the frame uniforms. |
| Wait for `vis.motion` writers before any TAA | Blocks the fix on four layers. Camera-motion reprojection already handles the static world, which is almost all of the Valley View. |
| FSR 2 / DLSS | ARCHITECTURE 6: DLSS needs interop outside wgpu; an FSR 2 port remains the fallback if our TAAU is not good enough at `render_scale` below 1. |

## Consequences

- The live Valley View stops flickering at rest (luma change 14.3 to 2.2 levels) and is 2.6 to 3x steadier in motion. The cost is 0.12 ms p50.
- Still frames gain the sub-pixel detail of 8 jittered samples. Under fast motion the image softens: the clip and the speed-dependent weight trade ghosting for blur, which is the usual TAA trade.
- Layers must not add their own per-frame noise without telling render-core: TAA averages it (good), but noise faster than the clip can follow shows as residual crawl. lighting.sun's per-frame contact-ray jitter now converges instead of flickering.
- The bench needs a flicker metric: tflick against a 16-spp truth (see the update above), not d1/d2.
- render-core must own the pass, the history textures (2 x 16.6 MB at 1080p, as ARCHITECTURE 6 budgeted) and, later, `vis.motion`.

## How we would know we were wrong

- Visible ghosting trails behind moving blades or tree crowns in the replay recordings, or the flicker metric in motion not improving once plant-motion lands. Then the per-object `vis.motion` writers become a prerequisite.
- Rotation jitter changing terrain selection or tree culling at frame rate (cluster churn or pops measured by ADR 0010's pop gate with TAA on). Then jitter moves into the projection (core-coords field) and selection takes the unjittered camera.
- The pass exceeding 0.3 ms p99 on the reference machine with the desktop idle.
