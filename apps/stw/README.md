# stw: The Dive skeleton app (render-core-0009)

The one app the layers plug into. It opens a window and runs **one** render-core frame graph containing every shipped layer, connected only through each layer's published contract. Layers that do not exist yet have named, empty slots in the graph at their place in the frame and are listed on the overlay. Shading is crude on purpose: the point is that the pieces run together, live, inside the frame budget, and that each new layer has a socket to plug into.

## Run

```sh
CARGO_BUILD_JOBS=4 nice -n 19 cargo build --release -p stw-app
tools/gpu-lock --shared target/release/stw                      # window, golden path on loop
tools/gpu-lock --shared target/release/stw --fly                # start in interactive flight
tools/gpu-lock --shared target/release/stw --frames 2400:4278   # only the last part of the path
```

Needs the terrain pages at `$STW_DATA/derived/terrain/v1` (1.5 GB, built by `layers/terrain/tools/build_pages.py`) and slangc (see render-core's build.rs). Loading takes 2 to 14 s.

Keys: **Tab** playback / fly (fly starts from the current pose). Fly: **W A S D** move, **E Q** up and down, left or right mouse drag to look, arrows turn, mouse wheel or **+ -** speed (`v = k d`, flight-camera's speed model). **Space** pause, **[ ]** playback step, **T G** sun time +/- 30 min, **L** terrain level colours, **H** hide the overlay, **Esc** quit.

Options:

| Option | Meaning |
|---|---|
| `--path NAME\|FILE` | path under `bench/paths/` (default `dive-orbit-to-valley`) |
| `--planet sphere\|wgs84` | planet the path is evaluated on (default `wgs84`, see "Golden path" below) |
| `--frames A:B`, `--step N` | path frame range and frames advanced per rendered frame |
| `--once` | stop at the end of the path instead of looping (timing runs) |
| `--size WxH`, `--window WxH` | render size (default 1920x1080) and window size; present scales |
| `--utc YYYY-MM-DDTHH:MM` | time for the Sun (default 2026-10-01T22:30, sun about 28 deg up) |
| `--stats FILE.jsonl` | one record per frame and per GPU timing, flushed as they arrive; `FILE.summary.json` at the end |
| `--per-pass` | time every pass instead of pass groups (profiling mode, costs about 2 us per pass) |
| `--sync-select` | terrain selection on the render thread (deterministic, slow: 20 to 200 ms per frame) |
| `--target-px`, `--margin` | terrain selection error target and frustum widening for async selection |
| `--no-placeholders` | leave the empty slots out (to measure their cost) |
| `--headless` | no window; `--record OUT.mp4` pipes frames to ffmpeg (readback makes its timings invalid), `--shots 200,4277 --warm 30` writes PPM stills |
| `--fly --fly-forward` | scripted fly test: interactive camera holding W (no input injection) |

## The frame

Registration order equals execution order (the graph orders passes from declared reads and writes; the order is printed at start-up):

| Pass(es) | Owner | What it contributes now |
|---|---|---|
| `terrain.generate`, `terrain.draw_forward` | terrain | The real Wasatch from the page pyramid (1 m lidar to 30 m GLO-30), CDLOD clusters, forward Lambert shade, terrain's own height haze. Selection runs on the CPU (see bottlenecks). |
| `app.terrain_bridge` | app glue | Copies terrain's depth into `vis.depth` and its 8-bit colour into `app.surface_ldr` (terrain's targets have no `TEXTURE_BINDING`; contract request 1). |
| `vegetation.envelope`, `terrain_micro.raster` | placeholders | Empty. Declare `vis.depth` writes so they sit in the geometry phase. |
| `lighting.inputs` | placeholder | Empty. Reads `vis.depth`, writes `light.placeholder` (lighting-gi horizon pages, sky, sun). |
| `app.surface_resolve` | app, stands in for material resolve | `color.hdr = terrain shade x E_sun / pi x pre_exposure`. `E_sun` is the ground irradiance under the camera: atmosphere's CPU transmittance (`sun_irradiance_at`) times celestial's top-of-atmosphere irradiance, faded below the horizon. |
| `water.surface` | placeholder | Empty, read-write `color.hdr`. |
| `atmosphere.lut`, `atmosphere.sky`, `atmosphere.composite` | atmosphere | Bruneton-style LUTs (Natural Present SLC), sky-view LUT, sky radiance written where `vis.depth == 0`. |
| `atmosphere.aerial`, `clouds.march`, `celestial.sky`, `render.taau` | placeholders | Empty. |
| `camera_optics.*` (6 passes) | camera-optics | GPU luminance histogram (read back 2 to 3 frames late), observer, bloom blur, sensor response and sRGB into `color.display`. The app meters the histogram (5 to 95% geometric mean), smooths it in log space (tau 0.4 s) and feeds `ExposureProgram::handheld()`; the same `pre_exposure` goes to the sky, the resolve and the optics. |
| `app.present` | app glue | Scales `color.display` to the window and draws the overlay (5x7 code font, one storage buffer of text cells). |

Other layers used on the CPU: **flight-camera** (path playback via `evaluate_path_with`, interactive `InteractiveCamera`, `v = k d`, distance from the app's `TerrainSurface`), **celestial** (`SkyState` for the chosen UTC: sun direction from the camera position, azimuth and elevation, TOA irradiance), **core-coords** (camera conversion, reversed-Z infinite view-projection, relative to eye), **planet-shape** (geodetic conversions).

The overlay shows FPS, frame p50/p99, GPU total, CPU record time, the camera (height, ground, distance, band, speed), sun, EV100, p50/p99 GPU ms per pass group against its budget (green within, yellow within 25%, red over), terrain selection and preparation, and the placeholder slots with their owners, budgets and status.

### Placeholder slots

| Slot | Budget ms | Owner, status |
|---|---|---|
| `vegetation.envelope` | 3.0 | ecology, trees-conifer, grass, shrubs, flowers: spikes S12, S13, S14 only |
| `terrain_micro.raster` | 0.1 | terrain-micro (M0): not specced; S10 ground spike |
| `lighting.inputs` | 1.5 | lighting-gi: horizon pages merged, not wired |
| `water.surface` | 0.4 | water-lakes, ocean: ocean-0005 open |
| `atmosphere.aerial` | (in atmosphere 0.5) | atmosphere-0005 claimed |
| `clouds.march` | 1.5 | clouds-0006 open |
| `celestial.sky` | 0.08 | celestial-0007 open (sun direction is already live) |
| `render.taau` | 0.3 | render-core: render scale 1.0 at M2 |

Material resolve has no slot: `app.surface_resolve` is the stand-in. Streaming (M0) has no slot: terrain keeps its own CPU residency.

## Porting a spike or layer in

1. Make the layer's GPU work a `stw_render_core::Pass` (or a small set) in the layer crate, with its inputs and outputs as named `ResourceId::Shared` resources from its README's Outputs section. The app must not reach into the layer's internals.
2. In `apps/stw/src/engine.rs` (`Engine::new`), replace the matching `add_slot(...)` call with the layer's passes, at the same position, and give them a timing group with `graph.set_timing_group`. Add the group's budget to `group_budget` with the source of the number.
3. Feed per-frame inputs in `Engine::render` from the shared frame state (camera, sun, `pre_exposure`), as the atmosphere and camera-optics feeds do; never read another layer's private state.
4. Remove the slot from `glue::SLOTS`, then run the golden path with `--once --stats` and compare against the numbers below.

A missing contract gets the smallest possible glue in `glue.rs` plus a written contract request (below), never an edit to another layer.

## Measured (render-core-0009, 2026-12-11)

Reference machine (RTX 4070 SUPER), windowed 1920x1080, Immediate present, exclusive `gpu-lock`, golden path `dive-orbit-to-valley` played once at one path frame per rendered frame (4,278 frames), async selection. **The desktop was in use** (owner session active, four monitors, load average about 20 from other agents). nvidia-smi at 100 ms: 66% of samples P0, 33% P3; only 39% at 2,750 MHz or more. The GPU works 0.45 ms of each 2.8 ms frame and drops its clocks in between, so the GPU ms below are upper bounds.

| | p50 | p99 | max | Budget |
|---|---|---|---|---|
| Frame (wall) | **2.76 ms** (276 FPS mean) | **15.9 ms** | 138 ms | 10.0 ms p99 |
| GPU total | 0.45 | 2.15 | 3.26 | |
| terrain (generate + draw) | 0.157 | 1.41 | 1.60 | 1.2 |
| app.terrain_bridge | 0.032 | 0.39 | 1.27 | 0.05 |
| app.surface_resolve | 0.030 | 0.065 | 0.094 | 0.3 |
| atmosphere | 0.046 | 0.070 | 0.74 | 0.5 |
| camera_optics | 0.134 | 0.50 | 0.91 | 0.4 |
| placeholders (8 empty) | 0.004 | 0.006 | 0.67 | 0.03 |
| app.present | 0.019 | 0.041 | 0.43 | 0.05 |
| CPU terrain prepare (render thread) | 1.44 | 11.5 | 79.5 | |
| CPU terrain select (worker) | 24.7 | 161 | 208 | 0.2 GPU |

Frame p99 by band: B0 8.7 ms, B1 5.8, B2 6.5, **B3 24.0** (1,352 frames; up to 31,780 clusters). 94 of 4,278 frames took over 10 ms; 46 of them had terrain prepare over 5 ms. Holes 0, page fallbacks 0, guard violations 0, wgpu errors 0. Per-pass profile (frames 2400 to 4278): `terrain.draw_forward` p50 0.32 p99 1.09, `terrain.generate` p99 0.012, `atmosphere.sky` p99 0.20, `camera_optics.observe` p99 0.094. The eight empty slots time at 0.004 ms p50 as a group. An A/B run without them (`--no-placeholders`, frames 2400 to 4278 started fresh) gave GPU p50 0.59 ms against 0.91 ms for the same frames inside the full run, but terrain alone differed by as much (0.32 vs 0.47 ms), which the slots cannot cause: start point (selection history) and clock state dominate, so the A/B says nothing beyond the 0.004 ms measured directly. Raw data: `out/stw/t1-*.jsonl` (local, not in git).

## Bottlenecks, in order

1. **CPU terrain selection**: 25 ms p50, 161 ms p99 on a worker thread. The view lags 15 frames at p50 and 32 at p99 (blurry or coarse terrain right after fast moves). Fixed by terrain-0003 (GPU selection, branch `terrain/0003-gpu-selection`, not merged); integrate `GpuSelect::prepare_gpu` in `Engine::render` when it lands.
2. **CPU terrain prepare on the render thread**: p99 11.5 ms, max 79 ms, after each new selection (up to 1,731 new clusters generated in a frame). It is the main cause of the 15.9 ms frame p99 (B3 p99 24 ms). Also goes away with GPU selection.
3. **terrain GPU** p99 1.41 ms over its 1.2 budget at 31k clusters (draw_forward p99 1.09 ms), measured at partly low clocks.
4. **camera_optics** p99 0.50 ms over 0.4 (observe and blur spikes), probably clock state; recheck with the GPU kept busy.
5. Glue copies (`app.terrain_bridge`, 0.03 ms p50) exist only because of contract request 1.

## Golden path

`bench/paths/dive-orbit-to-valley.path.toml` names no planet, so flight-camera evaluates it on the R = 6,371 km sphere. There its final pose is 3.6 km above the terrain. The app evaluates it on WGS84 by default (`--planet`). Even then the path's target (40.5958, -111.7311, 3,453 m) is in the air: the terrain under it is at 2,885 m, so the path ends **569 m above the ground**, not on the valley floor. The path needs `planet = "wgs84"` and a ground target (request 5). Interactive flight does reach the ground: `--fly --fly-forward` from path frame 3300 descends to d = 1e-5 m with no holes reported.

## Contract requests

1. **render-core / terrain**: terrain should draw into `vis.depth` (and `vis.material_id` / `vis.buffer`) or create its targets with `TEXTURE_BINDING`. render-core's `vis.depth` has no `COPY_DST`, so the app imports its own `vis.depth` with the same name and format plus `COPY_DST`.
2. **surface-material (new contract, S15 gap 1)**: terrain publishes linear HDR shading inputs (normal, material id or albedo) instead of 8-bit sRGB lit colour. The resolve now multiplies an 8-bit shade by `E/pi`, which quantises dark shadows.
3. **terrain**: a 1-Lipschitz distance query for flight-camera. The app's `TerrainSurface` uses vertical height above `height_at(level 20)`, which overestimates distance on steep slopes.
4. **terrain `Look`**: sky colour, ambient and haze are app constants (`SKY_TINT`, `SKY_AMBIENT`, `HAZE_*` in engine.rs) until lighting-gi and atmosphere-0005 provide them.
5. **bench / flight-camera**: `dive-orbit-to-valley` needs `planet = "wgs84"` and a target on the ground.
6. **atmosphere**: above 100 km the height clamps, so the orbit sky is grey instead of black (atmosphere-0006).

## Next to plug in

1. terrain-0003 GPU selection (bottlenecks 1 and 2, B3 frame p99).
2. Fix the golden path (request 5) so it really lands in the valley.
3. Terrain into `vis.*` plus the surface-material contract; replace `app.surface_resolve` with real material resolve (soil, geology colours).
4. lighting-gi horizon pages into `lighting.inputs` (terrain shadows, sky occlusion).
5. atmosphere-0005 aerial perspective (replaces terrain's haze), atmosphere-0006 orbit.
6. celestial-0007 sun disc and stars.
7. clouds-0006.
8. Vegetation envelope from the S12, S13 and S14 spikes (the largest slot, 3.0 ms).
9. Water (ocean-0005), TAAU.

## Code

`src/main.rs` CLI, window loop, headless and recording, stats. `src/engine.rs` the frame graph and per-frame feeds. `src/glue.rs` app passes and placeholder slots. `src/camera.rs` playback and flight. `src/selection.rs` async CPU terrain selection and the terrain distance query. `src/overlay.rs` text grid and font. `shaders/app.slang` resolve and present.
