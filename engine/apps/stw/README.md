# stw: The Dive app (render-core-0009, -0010, -0011)

The one app the layers plug into. It opens a window and runs **one** render-core frame graph containing every shipped layer, connected only through each layer's published contract. Layers that do not exist yet have named, empty slots in the graph at their place in the frame and are listed on the overlay. Shading is crude on purpose: the point is that the pieces run together, live, inside the frame budget, and that each new layer has a socket to plug into.

## Run

```sh
CARGO_BUILD_JOBS=4 nice -n 19 cargo build --release -p stw-app
tools/gpu-lock --shared target/release/stw                      # window, the WGS84 dive on loop
tools/gpu-lock --shared target/release/stw --fly                # start in interactive flight
tools/gpu-lock --shared target/release/stw --frames 2400:4278   # only the last part of the path
```

Needs the terrain pages at `$STW_DATA/derived/terrain/v1` (1.5 GB, built by `layers/terrain/tools/build_pages.py`) and slangc (see render-core's build.rs). Loading takes 2 to 14 s.

Keys (interactive, valley-view-0002): **left click** captures the mouse (mouse look without a button; right-drag also looks), **Esc** frees it, **Esc Esc** (within 2 s) quits. On foot (`--stand` starts there): **W A S D** jog 3.5 m/s, **Shift** sprint 6.5, **Ctrl** walk 1.4, hold **C** or **Q** to lower the lens to 30 cm and move slowly, **Space** jump, **F** (or **V**) fly. Flying: **W A S D** along the view, **Space/E** up, **C/Q** down, mouse wheel or **+ -** speed setting (1 to 3,000 m/s, x1.5 per notch, default 10), **Shift** x5, **Ctrl** x0.2, **B** speed at least half the height above ground per second, **F** back on foot (falls to the ground). Arrows turn. **Tab** playback / fly (not with `--stand`), **P** (or Space in playback) pause, **[ ]** playback step, **T G** sun time +/- 30 min, **L** terrain level colours, **H** hide the overlay.

Options:

| Option | Meaning |
|---|---|
| `--path NAME\|FILE` | path under `bench/paths/` (default `dive-orbit-to-valley-wgs84`, see "Golden path" below) |
| `--planet sphere\|wgs84` | planet the path is evaluated on (default `wgs84`, see "Golden path" below) |
| `--frames A:B`, `--step N` | path frame range and frames advanced per rendered frame |
| `--once` | stop at the end of the path instead of looping (timing runs) |
| `--size WxH`, `--window WxH` | Render size (default 1920x1080) and output size. Headless movies honor both. Still shots and lighting dumps keep render dimensions. |
| `--utc YYYY-MM-DDTHH:MM` | world instant, UTC: Sun, Moon, stars and the season's data follow it (ADR 0039) (default 2026-10-01T22:30, sun about 28 deg up) |
| `--date YYYY-MM-DD --at MOMENT` | world instant by date and a moment solved at the standpoint (or the Dive target): `sunrise`, `noon` (default), `golden` (sun 6 deg, evening), `sunset`, `civil` (-6), `nautical` (-12), `night` (-18), `midnight`, or `HH:MM` local solar time |
| `--clock-rate R` | world seconds per real second (default 0: paused; R key cycles 0, 1, 60, 600) |
| `--scene NAME` | a named scene from `apps/stw/scenes.toml` (instant, optional standpoint and flags; flags on the command line win) |
| `--stats FILE.jsonl` | one record per frame and per GPU timing, flushed as they arrive; `FILE.summary.json` at the end |
| `--per-pass` | time every pass instead of pass groups (profiling mode, costs about 2 us per pass) |
| `--target-px` | terrain selection target (projected cell size in px, default 4) |
| `--page-uploads N` | terrain page uploads per frame (default 256) |
| `--no-placeholders` | leave the empty slots out (to measure their cost) |
| `--headless` | no window; `--record OUT.mp4` pipes frames to ffmpeg (readback makes its timings invalid), `--shots 200,4277 --warm 30` writes PPM stills |
| `--present fifo\|fifo-relaxed\|mailbox\|immediate` | window present mode (default `fifo`, vsync; `immediate` for windowed GPU timing runs). Headless never presents |
| `--frame-latency N` | swapchain frames in flight in the window (default 1, see "Smoothness") |
| `--frame-locked` | windowed playback advances one path frame per rendered frame, as headless runs do (default: real time) |
| `--clouds` | volumetric clouds (clouds-0006: `clouds.march`, `.reconstruct`, `.composite` in place of the placeholder) from the ERA5 2012-06-25T18 snapshot; needs the calibration cache in `$STW_DATA/derived/clouds/calibration` (copied from the pod; a missing cache is an error, solving it takes minutes of CPU). Off by default: over budget |
| `--no-sun-vis` | ignore `light.sun_vis` in the resolve (the lighting passes still run): before/after views |
| `--no-albedo` | terrain without its measured albedo (terrain-0011): the grey stand-in, and the atmosphere keeps its 0.3 default ground albedo instead of the regional mean under the camera (ADR 0016 decision 5): before/after views |
| `--snow` | measured snow cover (snow-ice-0001, `snow_ice.cover`) for the world date; without `--utc` the date becomes 2026-12-07T20:30 (fresh-snow scene, ADR 0020 proposed). Needs the field built by `pipeline/run.py snow.build <date>`; a date with no field within 12 h is an error. Off by default: over its proposed 0.15 ms |
| `--materials analytic\|pvt` | procedural surface detail (materials-0002 spike, ADR 0018): planet-fixed albedo variation and micro-relief on terrain and `--micro` grains, applied in the resolve through `materials_detail()` in `app.slang`. `analytic` evaluates band-limited noise per pixel (1.83 ms p99, pop-gate clean); `pvt` bakes albedo into a page cache (0.85 + 0.09 ms, fails the pop gate). Off by default: both over 0.3 ms |
| `--pvt-budget N` | page bakes per frame for `--materials pvt` (default 64) |
| `--pop-frames A,B,.. --pop-out FILE` | headless pop measurement (ADR 0010): at each listed path frame, render the same camera and frame index twice, the second time with the previous frame's LOD camera and one more frame of page bakes, and write the share of pixels whose display luma changed by more than 2 levels to FILE (JSONL). `STW_MAT_HASH=FILE` writes per-page content hashes at exit (`--materials pvt`) |
| `--sun-vis-debug combined\|contact\|horizon` | show one `lighting.sun` term as grey (0.3 albedo) instead of the shaded terrain |
| `--no-moonlight` | keep the Sun as the light at night (A/B). By default the Moon becomes the light (atmosphere, sky light, clouds, water, direct light and shadows) once its light on the ground beats the twilight sky (time-slider-0005) |
| `--observer camera\|auto\|eye` | who looks (time-slider-0003, work in progress): `camera` (default), `auto` (the camera while its exposure program can expose the scene, a dark-adapting human eye, camera-optics `EyeObserver`, below that: about 0.47 cd/m2 handheld; the eye starts adapted after a clock jump), `eye` always |
| `--shutter-max S` | longest shutter camera-optics' handheld exposure program may pick (default 1/30 s); e.g. `15` for a tripod night sky with stars |
| `--fly --fly-forward` | scripted fly test: interactive camera holding W (no input injection) |
| `--input-script FILE` | replay keys, mouse buttons and mouse motion (`src/script.rs`, examples in `scripts/`) through the live handlers on the wall clock. In the window real input is ignored and the window opens unfocused; with `--headless` the same live paths run offscreen (interactive controller, trees applying placements when ready, Fifo latency-1 present emulated at `--pace` Hz, default 60). `--record OUT.mp4` then writes a constant-rate screen recording of the presented image (`--record-width`, default 960; `STW_RECORD_CRF`, default 26) |
| `--taa on\|off` | temporal anti-aliasing (`app.taa`, ADR 0024 Proposed); default on for `--stand` in the window or a replay, off headless and in the bench |
| `--sens DEG` | mouse look, degrees per raw mouse count (default 0.066, Source's 0.022 x 3) |

Each flag may appear once. A repeated flag (for example a second `--utc` appended to a script's own) exits with code 2 and names the flag; before 2026-12-12 the first occurrence won silently.

### 1080p with four samples per displayed pixel

For a higher quality Valley View preview on a GPU with headroom, run the release build from the repository root.

```sh
STW_GRASS_PPR_SCALE=0.5 tools/gpu-lock --shared target/release/stw \
    --size 3840x2160 --window 1920x1080 --stand 40.701214,-111.858794,156,2 \
    --utc 2012-05-10T21:00 --grass --trees --shrubs --snow --materials analytic \
    --clouds --clouds-snapshot era5-2012-05-10T21 --clouds-profile valley-view
```

At an exact 2:1 ratio on both axes, the presentation shader averages each 2 by 2 block in linear light before drawing the overlay. Resizing to a different ratio restores point sampling. The grass scale keeps the blade counts used at 1080p. This mode shades four times as many pixels as native 1080p. It has no reference-machine timing clearance. The [motion test](../../layers/grass/tools/shimmer.sh) uses the v4n terrain pages and a fixed path for comparisons.

### Where the start goes, and shader edits without cargo

The log names every step of the load that took a second or more when it ends, and the whole list after frame 120 (`stw: start: ...`, main thread only: a step that waits for a thread shows the wait). `bench/start_time.sh OUT` runs it with an empty and a filled driver cache. Plants, clouds, stars, lakes and the first conifer map load on threads while the GPU and the terrain open; `STW_AHEAD=0` loads them one after another; the inputs are the same, equal pictures are not measured yet.

`tools/stw-live <flags>` runs the last build with the `.slang` files as they are now: only edited shaders are compiled, cargo is not called. The log names every shader taken this way. Rust edits, and structs both sides share, still need `cargo build`. It needs one build made with `SLANGC=$PWD/tools/slangc` (`tools/remote` sets it).

## Smoothness (render-core-0011)

The owner found interactive flight "super choppy" (85,553 frames at 625 fps mean, p99 6.0 ms, max 144 ms). Three causes, fixed or attributed here:

1. **Camera time was frame-locked.** Flight took at least one 10 ms step per rendered frame (`n = floor(acc / DT).clamp(1, 10)`), so at 1.4 ms frames the camera moved about 7x too fast and its speed followed the frame time; playback advanced one path frame (10 ms) per rendered frame, 6x real time at 600 fps. Now flight runs a fixed-step accumulator on wall time (10 ms steps, at most 25 per frame) and draws the pose interpolated between the last two steps (`camera::lerp_state`: position, orientation slerp, distances, velocity); windowed playback runs path time on the wall clock and interpolates between path frames. Headless runs (stills, recordings, timing) keep one path frame per rendered frame. Unit tests `flight_moves_with_wall_time_at_any_frame_rate` (frame times jumping between 1 and 16.7 ms, motion within 2% of speed x dt) and `realtime_playback_follows_the_wall_clock`.
2. **No vsync.** render-core configures windows with `Immediate` for timing. The app now reconfigures its window to `Fifo` (vsync) with `desired_maximum_frame_latency = 1`. On this desktop (X11, NVIDIA, four 60 Hz monitors; Mailbox is not offered: `[Fifo, FifoRelaxed, Immediate]`) Fifo `present` sometimes blocks for exactly 4 vsyncs (66 ms): with latency 2 on 23 of 852 frames, latency 3 on 36 of 673, latency 1 on 3 to 6 of about 680 (one run under heavier desktop load: 57 of 678). `--present immediate` restores the old behaviour.
3. **Hitches are the scheduler, not terrain.** The app now logs per frame the render thread's run-queue wait (`/proc/thread-self/schedstat`), its CPU time, the camera update, swapchain acquire and present. In a 20 s low-level headless flight (22,231 frames) the 3 frames over 25 ms spent 202 of 206 ms waiting for a CPU inside `graph.run_frame` (nice 19, desktop load average 5 to 20); terrain residency never exceeded 1 ms once the camera moved at its real speed (the old 7x-fast camera pulled pages in 7x faster: residency 40 to 122 ms in the old runs, not separable from scheduler wait then). **`/data/stw/throttle.sh` renices every process whose cwd or arguments contain `simulate_the_world`, so the owner's own windowed `stw` also runs at nice 19 and idle I/O within 30 s**: under agent load that alone produces 50 to 140 ms stalls. Since 2026-12-11 the script exempts windowed `stw` (no `--headless`), per the lead.

Measured, scripted flight (`--fly --fly-forward`, 15 s from the path start, RTX 4070 SUPER, shared lock, desktop in use, load average 4 to 24), smoothness r = camera displacement per frame / (camera speed x wall dt), ideal 1:

| Run | r mean | r CV | Frame p50 / p99 / max ms | Frames > 50 ms |
|---|---|---|---|---|
| before, headless | 5.09 | 0.526 | 1.64 / 48.3 / 140 | 29 of 3,030 |
| after, headless | 1.003 | **0.001** | 1.24 / 2.81 / 20.3 | 0 of 11,356 |
| before, window (Immediate) | 4.50 | 0.475 | 1.89 / 52.5 / 274 | 35 of 2,684 |
| after, window (Fifo, latency 1) | 1.006 | **0.001** | 16.66 / **17.96** / 66.5 | 3 of 681 |
| after, window playback (Fifo, latency 1) | 0.994 | 0.039 | 16.66 / 18.53 / 66.2 | 2 of 679 |

Playback before: 317 path frames per wall second (3.2x real time at 1 kHz render, varying with frame time); after: 100.0. Raw data: `out/stw/smooth/` (local).

## Live walk (valley-view-0002, 2026-12-11)

The owner's live sessions (`--clouds --trees --grass --materials analytic --stand ...`) showed holes and garbage when turning, flickering grass, movement that "felt terrible", and two "crashes". A scripted headless walk had looked clean, because it ran the deterministic still path. `--headless --input-script` now replays the window's live paths offscreen, so each fix is checked on the same input (`scripts/valley-walk-look.txt`: walk, sprint, look around, a 240 deg/s turn; `scripts/flicker.txt`: still, slow turn, walk).

Findings, each with its evidence:

1. **Holes on fast turns: terrain residency.** During the 240 deg/s turn the cluster pool fills (131,072), drawn clusters fall from 76,749 to 17, and missing nodes reach 61,496 (request list overflow). The ground vanishes under the grass for about 1 s (gallery 1031). Terrain owns this (node-bound padding, terrain-0019, and eviction of still-drawn ancestors).
2. **Flicker: no anti-aliasing at all.** `render.taau` was an empty slot and grass blades alias at 1 sample per pixel. `app.taa` (ADR 0024) cuts the ground-band flicker (mean frame-to-frame luma change, 8-bit levels) from 14.3 to 2.2 standing still, 53.4 to 20.7 turning and 40.9 to 13.3 walking, at 0.12 ms p50 GPU (gallery 1032, 1033).
3. **"Crashes" were the normal exit.** Both owner logs end with the summary that only the exit path writes, and the NVRM VA errors came 51 s after stw had exited. The /dev/nvidia mapping count stayed flat (114) over a 40 s windowed walk. Esc quit at once, and players press Esc to get the mouse back: now Esc frees the mouse and quitting takes Esc twice.
4. **Movement.** flight-camera's `v = k d` crawls near the ground, walking was a fixed 1.4 m/s with Shift 4, and Tab froze the view on the still `--stand` path. The movement is now a Quake/Source-style controller (`camera.rs`, unit tests for jog, sprint, stop, steps, a 56 deg ramp, fly speed and clearance) and a game fly mode.

## The frame

Registration order equals execution order (the graph orders passes from declared reads and writes; the order is printed at start-up):

| Pass(es) | Owner | What it contributes now |
|---|---|---|
| `terrain.page_bounds`, `terrain.select`, `terrain.sel_readback`, `terrain.generate`, `terrain.draw_forward` | terrain | The real Wasatch from the page pyramid (1 m lidar to 30 m GLO-30). Selection is GPU-driven (terrain-0003, `TerrainGpu::prepare_gpu`; the CPU only applies 1 to 3 frame old feedback: page uploads, slots, generation jobs). Forward Lambert shade lit by the atmosphere's sun and SH9 sky light (see `app.surface_resolve`); terrain's own haze is off. |
| `app.terrain_bridge` | app glue | Copies terrain's depth into `vis.depth` and its 8-bit colour into `app.surface_ldr` (terrain's targets have no `TEXTURE_BINDING`; contract request 1). |
| `vegetation.envelope`, `terrain_micro.raster` | placeholders | Empty. Declare `vis.depth` writes so they sit in the geometry phase. |
| `app.horizon_pages` | app, feeds lighting-gi | Horizon pages (lighting-gi-0002's GPU generator) for a clipmap around the camera: 6 cube-sphere levels x 3 x 3 pages, finest chosen so a page spans about twice the height above ground (L18 at most, 38 m texels), coarse levels first, at most one 64 x 64 page per frame, its data pages uploaded from terrain's pyramid over earlier frames (96 per frame). The generator's output buffer is imported as `light.horizon_pages`; one `HorizonPageDesc` per generated page (dual-basis affine map, so the non-square cube-sphere texels map exactly to first order). Stand-in for terrain's `terrain.height_pages` (terrain-0009). `src/horizon.rs`. |
| `lighting.sun` | lighting-gi | Sun visibility (lighting-gi-0004) without cascades (no casters in render-core's pools): horizon term from the pages above, contact rays in `vis.depth`, Live mode, key body from `sun::key_body` (refracted, Moon fallback). The four other lighting passes (`lighting.horizon`, `.sky`, `.env`, `.reflect`) are the layer's stubs, timed as placeholders. |
| `app.surface_resolve` | app, stands in for material resolve | `color.hdr = albedo / pi x (E_sun max(n.l, 0) + E_sky f(n)) x pre_exposure`, recovered from terrain's 8-bit shade (`engine::Lighting`). `E_sun`: atmosphere's transmittance (`sun_irradiance_at`, the CPU twin of `sun_radiance`) times celestial's top-of-atmosphere irradiance at the ground under the camera, faded out from +2 to -6 deg. `E_sky`: `atmosphere.sky_sh9` read back (1 to 3 frames late) and evaluated as `sky_irradiance(up)`; `f(n)` is terrain's `0.6 + 0.4 n.up`. Exact on horizontal ground within one sRGB step (unit test). Since render-core-0011 the direct part is multiplied by `light.sun_vis`: the shade is scaled by `(S n.l v + K f) / (S n.l + K f)` with terrain's per-channel weights S and K and the depth-derivative normal, so v = 1 is exact and v = 0 keeps the sky light (the normal only enters the split). Since terrain-0025 that normal, and the divisor where ground detail is applied, is `terrain.normal` (the normal terrain shaded with; ADR 0028 Proposed), the depth-derivative normal only where terrain has none: dividing by the shade at the mesh face normal drew terrain's level-32 faces at 2 cm. |
| `water.surface` | placeholder | Empty, read-write `color.hdr`. |
| `atmosphere.lut`, `atmosphere.sky`, `atmosphere.composite` | atmosphere | Bruneton-style LUTs (Natural Present SLC), sky-view LUT, SH9 and aerial-perspective froxels; the composite writes the sky where `vis.depth == 0` and applies aerial perspective (per-pixel transmittance, froxel or marched in-scatter) to every geometry pixel (atmosphere-0005, -0007). Layered density profile; above 100 km the sky is marched per pixel, so space is black and the limb is drawn (atmosphere-0006). Each frame the app puts the atmosphere on the nadir sphere (`nadir::nadir_sphere`: Gaussian radius under the camera, whole km), sets the LUT pass's params (rebuilt only when that radius changes) and `frame.up` / `frame.height_m` from it; the CPU sun transmittance uses the same params (render-core-0011). |
| `app.sky_sh9_readback` | app glue | Copies the 144-byte `atmosphere.sky_sh9` into a 3-buffer mapped ring for the CPU (terrain takes its sky light as a `Look` constant). |
| `celestial.sky` | celestial | Sun and Moon discs, 45,585 star splats and the Gaia Milky Way cube, added into sky pixels after `atmosphere.composite` and attenuated by the atmosphere's LUT transmittance (bound through `stw_atmosphere::sky_pass::consumer_layout`, injected as `AtmosphereLink`). Fed per frame with the same camera-relative view-projection as the atmosphere, `pre_exposure`, and the `SkyState` the sun direction comes from. Star data from `$STW_DATA/derived/celestial/*_research.*` (CC BY-NC, never in git); missing data falls back to `SkyData::none()` (discs only), printed at start-up. Stars and the Milky Way skip themselves when they would be under 10^-4 of display white, so daylight frames draw only the discs (render-core-0011). |
| `clouds.march`, `render.taau` | placeholders | Empty. With `--clouds`, `clouds.march` is replaced by clouds-0006's three passes (after `celestial.sky`, so clouds cover the discs and stars), fed per frame with the camera, the camera-relative view-projection, `pre_exposure`, velocity, `dt` and seconds since the snapshot (sum of `dt`); the history resets on the first frame and on jumps over 50 km. |
| `camera_optics.*` (6 passes) | camera-optics | GPU luminance histogram (read back 2 to 3 frames late), observer, bloom blur, sensor response and sRGB into `color.display`. The app meters the histogram (`engine::meter`: 5 to 95% geometric mean of the pixels brighter than black space, 0.01 cd m^-2, when at least 2% of the frame is; else the whole frame, so night is unchanged; render-core-0011, because atmosphere-0006's black space blew the orbit Earth out to white), smooths it in log space (tau 0.4 s) and feeds `ExposureProgram::handheld()`; the same `pre_exposure` goes to the sky, the resolve and the optics. |
| `app.present` | app glue | Scales `color.display` to the window and draws the overlay (5x7 code font, one storage buffer of text cells). |

Other layers used on the CPU: **flight-camera** (path playback via `evaluate_path_with`, interactive `InteractiveCamera`, `v = k d`, distance from the app's `TerrainSurface`: ellipsoidal height above terrain's `height_at` at vertex level 32, the surface drawn next to the camera), **celestial** (the `celestial.sky` pass above, and `SkyState` for the chosen UTC: sun direction from the camera position, azimuth and elevation, TOA irradiance), **core-coords** (camera conversion, reversed-Z infinite view-projection, relative to eye), **planet-shape** (geodetic conversions).

The overlay shows FPS, frame p50/p99, GPU total, CPU record time, the camera (height, ground, distance, band, speed), sun, EV100, p50/p99 GPU ms per pass group against its budget (green within, yellow within 25%, red over), terrain selection and preparation, and the placeholder slots with their owners, budgets and status.

### Placeholder slots

| Slot | Budget ms | Owner, status |
|---|---|---|
| `vegetation.envelope` | 3.0 | ecology, trees-conifer, grass, shrubs, flowers: spikes S12, S13, S14 only. With `--grass`, replaced by grass-0002's three passes (`grass.place` compute, `grass.canopy` and `grass.draw` raster onto `app.surface_ldr` and `vis.depth` after `app.terrain_bridge`; timing group `grass`, budget 2.75 ms, see layers/grass/README.md) |
| `terrain_micro.raster` | 0.1 | terrain-micro (M0): not specced; S10 ground spike |
| `water.surface` | 0.4 | water-lakes, ocean: ocean-0005 open |
| `clouds.march` | 1.5 | clouds-0006 open |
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

## Measured (render-core-0010, 2026-12-11)

RTX 4070 SUPER, **desktop in use** (owner session, four monitors, load average 13 to 46 from other agents), **headless** 1920x1080 (no present; 0009's numbers above were windowed, so do not compare across the two), exclusive `gpu-lock`, `nice -n 19`, golden path `dive-orbit-to-valley` evaluated on WGS84, played once (4,278 frames). "Before" is main at `721aea1` (CPU selection, terrain haze, constant sky light); "after" is this branch. nvidia-smi at 100 ms: 33 to 98% of samples in P0 and only 33 to 75% at 2,500 MHz or more, so GPU ms are upper bounds. Frame wall times swing with CPU load: the process runs at nice 19 while other agents keep the load at 13 to 46, and the slow frames left after the change show small terrain, record and engine CPU times (time lost waiting for a CPU, not engine work).

| Run (load average) | Frame p50 | Frame p99 | Terrain CPU p99 (render thread) | CPU selection (worker) p99, lag p99 | Frames > 10 ms |
|---|---|---|---|---|---|
| before, pair 1 (13) | 1.36 | 5.80 | 5.05 (prepare) | 80 ms, 47 frames | 1 |
| after, pair 1 (13) | 1.20 | **3.12** | **0.43** | none (GPU, same frame) | 5 |
| before, pair 2 (30) | | 50.7 | 46.0 | 287 ms | 768 |
| after, pair 2 (30) | | 20.9 | 2.83 | none | 134 |
| before, final (42 to 46) | 2.71 | 10.32 | 9.00 | 109 ms | 72 |
| after, final (42 to 46) | 1.21 / 1.04 | 4.72 / **1.90** | 0.41 / 0.30 | none | 14 / 1 |
| after, default `dive-orbit-to-valley-wgs84` (42 to 46) | 1.12 | 2.40 | 0.42 | none | 2 |

GPU groups, final pair (after run 2; before in brackets), p50 / p99 ms: terrain 0.255 / 0.878 (0.154 / 1.747; now includes `terrain.select` and friends, budget 1.2), atmosphere 0.237 / 0.702 (0.384 / 0.699; budget 0.5), camera_optics 0.122 / 0.332 (0.131 / 0.474), app.terrain_bridge 0.029 / 0.033, app.surface_resolve 0.029 / 0.032, app.present 0.018 / 0.019, placeholders 0.004 / 0.006, app.sky_sh9_readback 0.005 / 0.008 (separate run, see the log). GPU total p50 0.97, p99 1.55 ms. Terrain CPU breakdown after: residency (page uploads, slots, generation jobs) p99 0.27 to 0.36 ms, selection records p99 0.05 to 0.07 ms; the first frame costs 90 to 180 ms (384 root clusters and the pinned pages). Ancestor fallback p99 118 to 203 clusters of about 30,000, overflow 0, capped 0. Raw data: `out/stw/timing/` (local, not in git).

Near ground (`dive-orbit-to-summit`, fixed path): ground drawn at every checked frame down to d = 2.4 cm (gallery 780). Aerial perspective, sun and sky light: gallery 781, 782; on horizontal ground the resolve reproduces `albedo / pi x (sun_radiance x cos + sky_irradiance(up))` within one sRGB step (unit test `horizontal_ground_gets_sun_plus_sky_irradiance`). At the path end at 22:30 UTC (sun 27.6 deg): direct 127.1 W m^-2 normal to the beam and sky 11.9 W m^-2 on horizontal ground (green channel), a sky to direct ratio of 0.20 on the horizontal where the old constants gave about 0.12.

Not yet measured: the reference-machine gate run (exclusive, desktop idle, not niced, windowed), L40S numbers (no build on the pod this round: the lead moved the work back to the local GPU, and the pod GPU was busy with another render).

## Measured (render-core-0011, 2026-12-11)

### celestial.sky

RTX 4070 SUPER, **desktop in use** (owner session, four monitors, load average 12 to 19 falling from 39), headless 1920x1080, exclusive `gpu-lock`, `nice -n 19`, `dive-orbit-to-valley-wgs84` played once (4,279 frames). "Before" is main's render-core-0010 binary, "after" this branch; runs interleaved. nvidia-smi at 100 ms: 92 to 100% of samples P0, 51 to 79% at 2,500 MHz or more (median 2,715 to 2,820 MHz).

| Run | Frame p50 / p99 ms | GPU total p50 / p99 | celestial p50 / p99 (budget 0.08) | at >= 2,500 MHz |
|---|---|---|---|---|
| before, day 1 | 1.01 / 1.90 | 0.866 / 1.599 | | 51% |
| after, day 1 | 1.11 / 2.17 | 0.983 / 2.008 | 0.027 / 0.079 | 77% |
| after, day 2 | 1.00 / 2.26 | 0.931 / 2.139 | 0.027 / 0.071 | 51% |
| before, day 2 | 0.91 / 1.71 | 0.876 / 1.606 | | 79% |
| after, night 06:00 UTC | 0.88 / 1.73 | 0.865 / 1.612 | 0.027 / 0.072 | 79% |
| before, night | 0.83 / 1.63 | 0.809 / 1.573 | | 77% |

`celestial.sky` is within its 0.08 ms in every run (max 0.079 in day 1; one 0.162 ms outlier in day 2). In the night runs stars and the Milky Way are drawn from 574 km down (`drawn` flags in the stats file); in daylight only the discs. The GPU p50 cost is the pass's 0.03 ms plus its timestamps. The higher GPU p99 in the two day "after" runs comes from groups the change does not touch (`app.surface_resolve` p99 0.12 and 0.21 against 0.03, `app.terrain_bridge` 0.13 and 0.21, `camera_optics` 0.39 and 0.83 against 0.13 and 0.27), so it is clock and desktop noise, not the pass; the night pair, at equal clocks, differs by 0.04 ms p99. Raw data: `out/stw/timing/` (local).

Stills (gallery 820): in daylight, looking at the Sun, the atmosphere's Mie aureole already saturates a region larger than the 0.53 deg disc at the auto exposure, so the disc adds nothing visible (max one code value). At night the handheld program runs out at 1/30 s and ISO 12,800 (EV100 1.9): the stars are drawn (up to 47 codes on 3,203 pixels against the before frame) but sit in the sensor noise. With `--shutter-max 15` (EV100 -6.9) the star field and Milky Way show above the ridge. No validation errors, no panics.

### atmosphere-0006 (orbit sky, layered profile, nadir sphere)

Same setup, load average 31 to 38, 48 to 86% of samples at 2,500 MHz or more. "Before" is still the render-core-0010 binary (no celestial; celestial costs 0.027 ms p50, above). Two interleaved pairs on `dive-orbit-to-valley-wgs84` in daylight:

| Run | Frame p50 / p99 ms | GPU total p50 / p99 | atmosphere p50 / p99 (budget 0.5) | at >= 2,500 MHz |
|---|---|---|---|---|
| after 1 | 1.20 / 2.96 | 1.128 / 2.586 | 0.406 / 0.820 | 48% |
| before 1 | 1.03 / 2.62 | 0.981 / 2.147 | 0.235 / 1.059 | 65% |
| after 2 | 1.08 / 3.28 | 1.069 / 1.739 | 0.421 / 0.824 | 64% |
| before 2 | 1.01 / 2.16 | 0.992 / 1.932 | 0.234 / 0.703 | 86% |

atmosphere by camera height (p50 / p99 ms, after vs before): above 100 km **0.71 / 1.4 to 2.9** vs 0.39 to 0.46 / 0.69 to 1.07; 15 to 100 km 0.75 / 0.76 vs 0.70 / 0.73 to 0.89; 1 to 15 km 0.27 / 0.76 vs 0.23 / 0.70; near the ground 0.29 / 0.30 vs 0.23 / 0.25 to 0.37. The per-pixel orbit march (32 segments on every space and ground pixel) costs about 0.3 ms more above 100 km on this GPU, and the layered profile about 0.06 ms near the ground; the group is over its 0.5 ms above 15 km both before and after (atmosphere's own RTX 4070 SUPER run is still open in its README). The LUTs were built once per run (the nadir radius did not change along this path). celestial in the same runs: 0.027 ms p50, p99 0.03 to 0.11 above 100 km.

Stills (gallery 822): space is black and the limb is drawn. With the old meter (5 to 95% of the whole frame) the black space made auto exposure run to its handheld limit (EV100 1.9 at 10,000 km) and the Earth was white; the space-aware meter gives EV100 14.5 at 10,000 km and 14.9 at 574 km, the same as on the ground (15.1). Remaining: the whole Earth disc is lit evenly, no terminator, because terrain's shade takes one sun and sky value per frame (contract request 2).

### Sun visibility (lighting-gi-0004)

RTX 4070 SUPER, desktop in use (load average 4 to 15), headless 1920x1080, exclusive `gpu-lock`, golden dive at the default UTC (sun 10 to 25 deg), 4,279 frames. "Before" is this branch without the sun-visibility commit (same main, nadir sphere included).

| Run | Frame p50 / p99 ms | GPU total p50 / p99 | lighting.sun p50 / p99 (budget 0.80) | lighting.horizon p50 / p99 / max (budget 0.10) | at >= 2,500 MHz |
|---|---|---|---|---|---|
| before 1 | 1.18 / 3.80 | 1.201 / 3.572 | | | 47% |
| after 1 (finest level from ellipsoid height) | 1.55 / 3.43 | 1.525 / 3.202 | 0.239 / 0.417 | 0.002 / 1.066 / 3.22 | 70% |
| before 2 | 1.12 / 1.90 | 1.101 / 1.845 | | | 64% |
| after 2 (same) | 1.42 / 2.37 | 1.405 / 2.309 | 0.239 / 0.423 | 0.002 / 0.864 / 1.37 | 89% |
| after 3 (finest level from height above ground, final) | 1.41 / 2.63 | 1.462 / 2.543 | 0.237 / 0.419 | 0.002 / 0.992 / 2.03 | 62% |

- `lighting.sun` is within budget (0.24 ms p50, 0.42 p99), most of it the Live contact rays; it adds about 0.3 ms to the GPU p50.
- `lighting.horizon` is **over budget on the frames that generate a page**: 162 pages over the dive (L12 to L18, 1,057 data-page uploads), 0.4 to 2.0 ms each; every other frame costs 0.002 ms. The clipmap is complete on 4,132 of 4,279 frames. Time-slicing one page over several frames needs a row-range (or texel-range into a page slot) dispatch in `horizon_gpu` (contract request 9).
- Stills (gallery 860, sunset 00:45 UTC, sun 3.7 deg): ridges throw long shadows across sunlit slopes. Near the ground the 38 m L18 texels show as stair-steps along the shadow edge (190 m above the slope); finer levels cost more pages per frame and a shorter reach (7 levels of 9 pages fill the 64 descriptors).
- lighting-gi-0009 (contract request 9 resolved: `HzJob::slice` generates a page's sector pairs over several frames): L40S, exclusive lock, golden path, default UTC: `lighting.horizon` p50 / p99 / max 0.0014 / 0.623 / 1.221 ms before, 0.0014 / 0.088 / 0.097 after; GPU total p99 1.573 to 1.181. The finest level now goes to L21 (4.8 m texels; `MIN_SPAN_M` 300 m), pairs per frame by level from the RTX 4070 SUPER one-page latency (`PAIRS`). Cost: 265 pages over the dive (was 162) and the clipmap is complete on 2,668 of 4,279 frames (was 4,132); stills in gallery 900 and 901, including a page-boundary seam while it fills.
- No casters: trees and rocks do not shadow yet (cascades need geometry in render-core's pools, lighting-gi integration note item 5).

### clouds-0006 behind `--clouds`

Same machine, exclusive lock, load average 27 to 37 (desktop busy), 56% of samples at 2,500 MHz or more, default UTC, whole golden dive: frame p50 3.58 ms, p99 10.17; GPU p50 3.49, p99 9.86. **clouds p50 1.89, p99 8.45, max 38 ms** (budget 1.5). By height: above 100 km p50 0.96 / p99 6.26; 15 to 100 km 2.75 / 3.85; 1 to 15 km 3.63 / 9.67; near the ground 2.12 / 3.65. clouds-0006 measured 3.61 ms p99 on the L40S; clouds-0010 (baked density volume) is the fix. Gallery 861.

## Bottlenecks, in order

1. **CPU contention, not the engine**: with terrain CPU at 0.3 to 0.4 ms p99 the remaining frame spikes on this machine come from the scheduler (nice 19 at load 13 to 46). The gate needs the lead's reference-machine run.
2. **atmosphere** p99 0.70 ms over its 0.5 budget, p50 0.24. Since atmosphere-0005 the composite applies aerial perspective to every geometry pixel and marches in-scatter per pixel above 15 km (atmosphere README: 0.30 ms composite at altitude on the L40S). Measured here at partly low clocks; check against the atmosphere's own 4070 SUPER run.
3. **terrain GPU** p99 0.88 to 1.31 ms against 1.2 (selection now inside the group: `terrain.select` 0.13 ms p99 on the L40S per terrain-0003).
4. **terrain CPU** 0.30 to 0.43 ms p99 against 0.2: residency job building (terrain-0003's open item), not selection.
5. Glue copies (`app.terrain_bridge`, 0.03 ms p50) exist only because of contract request 1.

## Golden path

`bench/paths/dive-orbit-to-valley.path.toml` names no planet, so flight-camera evaluates it on the R = 6,371 km sphere, and its target (40.5958, -111.7311, 3,453 m) is in the air even on WGS84: the terrain there is at 2,886.32 m (terrain `height_at`, vertex level 32), so it ends **569 m above the ground**. Its pose and node hashes are pinned, so it stays as is. The app now defaults to **`dive-orbit-to-valley-wgs84`** (written by `bench/paths/make_paths.py`, which still writes the golden files byte-identical): same keys, `planet = "wgs84"`, target on the ground. Its last pose is 0.68 m above the target and 2.31 m above the ground under the camera (the camera is 1.9 m west of the target on a slope of about 40 deg). The landing point is still the golden path's spot on the Broads Fork slope; a graminoid landing site from ecology-0003 is a follow-up (flight-camera, bench).

`dive-orbit-to-summit` (the lead's fly-in path): its target height came from the old level-20 distance query and lay 0.57 m inside the summit rock; it now sits on the rock (3,425.17 m) and the dive continues to 2.4 cm above it.

## Contract requests

1. **render-core / terrain**: terrain should draw into `vis.depth` (and `vis.material_id` / `vis.buffer`) or create its targets with `TEXTURE_BINDING`. render-core's `vis.depth` has no `COPY_DST`, so the app imports its own `vis.depth` with the same name and format plus `COPY_DST`.
2. **surface-material (new contract, S15 gap 1)**: terrain publishes linear HDR shading inputs (normal, material id or albedo) instead of 8-bit sRGB lit colour. Today the app sets terrain's `Look` per frame so its 8-bit shade can be turned back into `albedo / pi x (E_sun cos + E_sky f(n))` (`engine::Lighting`), dividing out terrain's fixed sun tint (1, 0.96, 0.90). With linear inputs the resolve calls atmosphere's per-pixel `sun_radiance(pos)` and `sky_irradiance(n)` (orbit views then shade the terminator, and tilted ground gets the SH9 lobe instead of `0.6 + 0.4 n.up`).
3. **terrain**: a 1-Lipschitz distance query for flight-camera. The app's `TerrainSurface` uses the vertical height above `height_at` at vertex level 32, which overestimates distance on steep slopes (by 1 / cos(slope)).
4. Done in render-core-0010: terrain's `Look` comes from the atmosphere (sun transmittance and `atmosphere.sky_sh9`), its haze is off.
5. Done in render-core-0010 as an unpinned copy (`dive-orbit-to-valley-wgs84`); switching the golden path itself is a bench decision (new `paths_version`).
6. Done in atmosphere-0006, wired in render-core-0011: black space and the limb from orbit.
7. **terrain** (found in render-core-0010, not fixed here): the CPU path's `make_job` asserts `V - P <= 22`, and a cold jump to a pose 0.5 m above the summit with a 256-page upload budget panics there (a level-29 cluster falls back to a level-9 page). The GPU-driven path walks the page chain and did not hit it; `terrain-bench` and `terrain-render` still use the CPU path.
8. **atmosphere** (ADR 0016): the app leaves `SkyFrameInput::ground_albedo` at the 0.3 default; the regional albedo should come from terrain or materials once they publish one.
9. **lighting-gi** (render-core-0011): `horizon_gpu::dispatch_pages` generates whole 64 x 64 pages (0.4 to 2.0 ms each at L12 to L18 on the 4070 SUPER); a dispatch over a row range of a page (or item mode writing into a page slot) would let the app spread one page over 4 to 8 frames and stay near the 0.10 ms line. Also: `add_lighting` always registers the four stub passes; an option to register only `lighting.sun` would save their timestamps.
10. **terrain** (terrain-0004 note, checked in render-core-0011): the app uses `prepare_gpu`, which selects for the current camera and morphs from that same camera, and sets `morph_target_px` from the app's `--target-px` (`SelectParams::target_px`), so the "lagged camera" case of the CPU `prepare` path does not apply. No change needed.

## Next to plug in

1. Terrain into `vis.*` plus the surface-material contract (requests 1 and 2); replace `app.surface_resolve` with real material resolve and per-pixel `sun_radiance` / `sky_irradiance`.
2. lighting-gi sky occlusion, env and reflections (sun visibility is in, render-core-0011; cascades wait for casters in render-core's pools).
3. Done: atmosphere-0006 orbit and celestial-0007 (render-core-0011).
4. Done behind `--clouds` (clouds-0006, render-core-0011); default on once clouds-0010 fits 1.5 ms.
5. Vegetation envelope from the S12, S13 and S14 spikes (the largest slot, 3.0 ms).
6. Water (ocean-0005), TAAU.
7. A graminoid landing site for the WGS84 dive (ecology-0003).

## Code

`src/main.rs` CLI, window loop, headless and recording, stats. `src/engine.rs` the frame graph and per-frame feeds. `src/glue.rs` app passes (bridge, resolve, SH9 readback, present) and placeholder slots. `src/camera.rs` playback and flight. `src/surface.rs` the terrain distance query. `src/overlay.rs` text grid and font. `shaders/app.slang` resolve and present.

## Time and season keys (ADR 0039, time-slider-0002)

T / G: plus or minus 30 min (Shift: 5 min), carrying across midnight. `.` / `,`: plus or minus 1 day (Shift: 1 month). R: clock speed (paused, 1x, 60x, 600x). 1 to 7: sunrise, noon, golden hour, sunset, end of civil, nautical and astronomical twilight on the current date at the camera. F1 to F8: the scenes of `apps/stw/scenes.toml` in file order (F1 golden hour over Lake Blanche, F2 Great Salt Lake sunset, F3 last light on the Wasatch): instant, standpoint, eye height and field of view; aerial scenes start flying. After a jump the shadows take about 400 frames to settle, and a jump that changes the season data also reloads it. The HUD shows Mountain and UTC time, sun and Moon elevation, the Moon's lit fraction, and the season data in use (albedo window, lake month, snow, cloud snapshot). A date step that changes that data rebuilds the engine for the new date (about 5 s on the L40S, synchronous for now).

### Olympus close replay, valley-view-0007 (experimental)

With the [Olympus path](../../docs/goals/olympus-four-views.md) use `STW_COARSE_TALUS=1`, `--micro --rock --materials analytic --forest --frames 3800:8300` to inspect the summit. This switches the single active micro recipe everywhere in the replay. Only the extra resolve blend is gated by exposed class 1 quartzite, slope, fraction and range. The seed and grain addresses stay fixed through the turn. Recipe proportions are estimates from a different summit viewpoint. Need local recipe selection, crest contours, cross-distance agreement and cost checks before promotion.

## Olympus close inspection (2026-12-12)

`--path olympus-ribs` is a synthetic pass across the northwest buttress. `olympus-west` is the separate aerial reference path. In the opt-in `STW_COARSE_TALUS=1 --micro --rock --materials analytic` experiment, 95846f38 includes sparse 2 m fragments and transfers their relative tilt, reflectance and sun factor to quartzite. These are ray intersections against the terrain-micro surface. The terrain silhouette and collision still follow the height field. The existing global recipe limits this to inspection until soil placement is available.

At frame 4700, 1280 x 720, 1.5 px selection, forest hidden, STW_ROCK_FLAT=1 (cell mean exposure), June 25 23:30 UTC and scene WB, the crop x 300..980 y 300..670 gains high-frequency luma std 10.41 to 11.80 (subtract sigma 1.5 px Gaussian), mean 111.81 to 112.75. 4 m runs made the ridge look rubble covered. The 2 m change barely affects the aerial pass (six-band error 0.193 to 0.192). See docs/goals/olympus-four-views.md.

### Cell seams and placement (2026-12-12, valley-view-0009)

With mean exposure and no forest, do not apply the binary stand solve to the residual. On the ribs pass a straight 38 m cell edge crossed the chute. It persisted with micro off (+47.73 luma codes versus +48.07), disappeared with geology off (-0.88), and fell to -1.61 with the mean solve. The four-view replay then showed the coarse fragment recipe on the valley floor. 7f5dcadd gates its visible tilt, albedo ratio and direct sun factor on exposure while keeping material detail. It still evaluates the global recipe. The mean solve is specific to STW_ROCK_FLAT=1 with forest off. Other profiles still need independent verification.

The combined run scores -2.35 on the chute, 0.226 on the west contrast test (original forest baseline 0.346, earlier inspection 0.193). The earlier inspection was closer on contrast but had cell boundaries. At 26 s, luma over 245 fell from 7% to 0.12% with fixed camera and the revised materials. See the reproduction in docs/goals/olympus-four-views.md. No claim of measured fragment sizes or real summit camera calibration.

### Closed rock mesh study (2026-12-12, valley-view-0010)

Set `STW_OLYMPUS_BLOCKS=1` to insert `app.blocks` between the terrain draw and depth copy. Unset for the control. One indexed draw of 24 vertices and 44 triangles per candidate. The field is built at startup using integer addresses on three cube levels and L23 height and normal queries. Dimensions taper with measured slope and toward the edge of the study window. Color is sampled from terrain albedo with local mineral variation. The pass writes depth, normal and lit color, so the rocks can occlude the skyline and participate in the engine's depth-based lighting. Collision, the terrain height API and distant horizon pages do not see these objects.

Use `olympus-ledge` (slow parallax study) or `olympus-ribs` with the camera settings in docs/goals/olympus-four-views.md. Keep `--micro` for smaller fragments. The low pass has about 13 m minimum clearance over the sampled terrain before extra rocks. Sizes, joint orientation and site coverage are hypotheses. The study has no streaming, mesh simplification or per-rock collision. It submits the entire window, including zero-area candidates, and costs GPU time even away from the site. Keep this opt-in.

In the 1280 x 720 ribs pose at frame 3000 the sky boundary rose by over 2 px in 353 columns (95th percentile over all columns 15 px). At each column compare the first pixel from the top that fails B > R + 19 and B > 115 in the two JPEGs. This tests that geometry changes the silhouette, not how well it matches a photo.

L40S 1080p close pass, frames 200:3400 step 3, exclusive locks, frame p99 10.369 and 6.763 ms versus 6.496 and 6.521 ms on the earlier no-mesh runs. Median frame 5.605 and 5.618 ms. Busy median clock 93.5% of maximum from 100 ms sampling. Timing indicative only, no reference result. One run went over the 10 ms target.

### Olympus video comparison (valley-view-0011)

See [the Axiom study](../../docs/research/olympus-axiom.md) for recording and scoring. The optional STW_OLYMPUS_LIFT=0.65 diagnostic tests residual darkening on exposed quartzite in the mean-cover, no-forest coarse fragment experiment. It changes reflectance on slopes and leaves the existing procedural relief intact. Omit it for normal operation. The June 26 00:15 trial improved intermediate-frame luma MAE from 28.784 to 28.537 at fixed light, with regressions near both ends. No maturity or performance gate change.

### Olympus substrate pilot (valley-view-0012)

The west flight exposed a hole in the canopy dataset. Tile 433_4501 was absent, and the study material window ended at easting 434000. Three rays through the apparent grass strip at reference second 9 hit west of that boundary. Rebuild the missing USGS tile with the existing geology tool and regenerate the measured canopy in a fresh directory. Run from the root with the pipeline Python environment.

```sh
export STW_CHM1M="$STW_DATA/derived/geology/lidar_canopy/v2/chm1m"
python layers/geology/tools/subcell_labels.py nodes 433_4501
python layers/geology/tools/subcell_labels.py run 433_4501
python layers/trees-broadleaf/tools/canopy.py "$STW_CHM1M" /tmp/oly-canopy47
python apps/stw/tools/olympus_substrate.py "$STW_CHM1M" /tmp/substrate55.bin
export STW_CANOPY_TILES=/tmp/oly-canopy47 STW_OLYMPUS_SUBSTRATE=/tmp/substrate55.bin
```

Check for 16 roof files covering 433..436 and 4499..4502. The 3 by 2 km material study uses six of those input tiles, with 40 m aprons. Its four channels estimate sheltered sediment, coherent slabs, broken faces and exposed upland terrain. The dominant slab normal is a terrain measurement. Its geological interpretation and all tint factors remain hypotheses. Linear coverage mips at 1, 2, 4 and 8 m share one local UTM approximation anchored at (435000, 4501000). The shader blends out over the outer 80 m. Keep this local experiment opt-in. Reference video is evaluation only.

Trial 50, 720p25 west video, 83 intermediate samples on the foreground mask. Baseline is flight 28 with the incomplete canopy. The result includes both changes. Lower is better.

| measure | 28 | 48 | 50 |
|---|---:|---:|---:|
| luma MAE | 29.548 | 29.359 | 29.068 |
| blurred MAE | 18.002 | 17.230 | 16.869 |
| local detail error | 3.213 | 3.149 | 3.131 |
| CIE76 | 8.160 | 7.966 | 7.742 |
| distance in a,b | 3.441 | 3.662 | 3.465 |

Normalize only the brightness of measured exposed slabs. Matching the three channels independently gave violet streaks (trial 49). A bright slab at 22 s remains too contrasty and the dark tower is still too light. No claim of a global solution.

Trial 53 (dbf4b560) retains all nonzero-volume instances in descending extent order. The CPU selects a prefix for an indirect draw, using distance to the study bounds and the camera's angular pixel size. The vertex shader fades the smallest chips to zero first. At fixed light on the orbit path (1080p step 10, 578 timed samples each, L40S exclusive, 99.4% median busy clock), median app.blocks fell from 0.186 to 0.001 ms in the first 110 samples and 0.188 to 0.162 ms after sample 250. Three close crops at 19, 23 and 29 s had no pixel changing over 15 luma codes. Frame p99 was 12.011 ms and is not a reference pass. No change in layer maturity.

### Side wall study (valley-view-0012, trial 57)

Regenerate the material file using a fresh path after 53. The fourth channel now measures bare upland support before classifying the slope. The shader uses the terrain footprint to blend across three fixed octaves. Each sample interpolates four integer-hashed mineral values inside a tetrahedron. Its exact plane gradient perturbs both ground and quartzite normals. Seams, roughness and albedo share the same field. This adds shading detail only. It does not move the silhouette or change collision geometry. Finer scales stop at a 4 mm lower bound on the scale selector.

Flight 55 vs 50 on 83 intermediate Axiom frames reduced detail gap from 1.551 to 0.384 but raised luma MAE from 29.068 to 29.992. Nine-frame windows in six 256 px crops per flight showed more motion-compensated residual in absolute luma codes on the west flight (1.45 to 1.82) and the close pass (2.65 to 3.18). Relative to local detail it changed from 0.195 to 0.191 and 0.280 to 0.268. These numbers include optical flow errors and video compression. Trial 57 filters the seam slope, fades the mean compensation with the active bands and retains less soft relief.

### 2026-12-12, Olympus dawn flight

`--path olympus-orbit` is a 58 s continuous WGS84 descent from 11,800 km range and a 381 degree circuit ending 398 m from the target. In a headless recording, `--utc 2012-06-25T08:00 --time-lapse 2012-06-26T00:15,24` advances the world clock from night to late afternoon local time in 24 path seconds and eases it to a stop. The explicit weather snapshot drifts at playback speed. This is a lighting study. It does not replay 16 hours of weather.

On the day side the camera holds a set exposure from orbit (EV100 14.6, `--orbit-ev EV100` changes it) and hands it back to metering between 3,000 and 150 km. This keeps the meter from blowing out the sunlit Earth against black space. `--exif` replaces it.

Replay of `gallery/live/olympus-orbit-v14.mp4` on the L40S. Set `STW_CANOPY_TILES` to the directory with the Olympus study's measured lidar tiles (including 433_4501) first.

```sh
STW_CLOUDS_SETTINGS=thick=1,sun=3,far=56,vbase=0.38,diffk=0.18 \
STW_SHADOW=slices=4 STW_STAND_CROWNS=0 STW_OLYMPUS_BLOCKS=1 STW_COARSE_TALUS=1 STW_ROCK_FLAT=1 STW_RECORD_CRF=24 \
tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" --path olympus-orbit --trees --forest \
  --clouds --clouds-profile valley-view --clouds-snapshot era5-2012-06-25T21 --materials analytic \
  --micro --rock --near-shadows --sky-vis --target-px 2.5 --taa on --aod 0.05 --response dorf \
  --look cinematic --wb d65 --orbit-ev 14.55 --no-vignetting --utc 2012-06-25T08:00 \
  --time-lapse 2012-06-26T00:15,24 --headless --no-hud --once --size 1920x1080 \
  --step 2 --record-fps 50 --record /tmp/olympus-orbit.mp4 --stats /tmp/olympus-orbit.jsonl
```

Use `--step 1` and `STW_SHADOW=slices=8` for the same 80 ms atlas refresh at 100 Hz. The timing run omits recording and holds the exclusive GPU lock. The 5,801-frame L40S v14 run returned 9.912 ms p99 frame, 8.330 ms p99 GPU and 112.87 ms peak frame. Busy samples had median clock 94% of maximum. Treat as diagnostic until full-clock reference hardware tests.

The v19 patch additionally estimates diffuse light arriving below the camera's sky probe. It integrates Rayleigh and aerosol single scatter over the missing column down to terrain and applies the cloud march's slab transmission to the vertical overlap with each measured layer. One column at nadir lights all visible terrain. The decoded cloud snapshot stays resident on CPU (about 129 MB). Long oblique views and multiple cloud decks still need regional probes.

v21 projects sunlight through the opacity-weighted cloud height each frame between map updates, and v22 anchors the atlas locally. The same full L40S timing run at v22 returned frame 6.395 ms median, 11.759 ms p99 and 112.464 ms maximum. GPU p99 was 8.313 ms. The frame p99 regressed from 9.912 ms in v14. 69 frames exceeded 10 ms (v14 had 58), including 68 before arrival at 24 s. Of 418 clock samples, 342 were above 25% utilization with median clock 94.6% of peak. This remains an experiment above the 10 ms frame target.

### Combined wall and orbit (valley-view-0014)

Trial 61 combines orbit v22, the measured six-tile substrate, persistent mineral joints and the optional `--look wide`. It uses the cinematic midtone settings but extends the highlight shoulder to 5.5 stops with strength 0.72. Leave the look off for Axiom measurements.

In 1080p50 playback at 42 s, the test crop x 180..1740, y 100..960 has 0.02% luma above 245 and 0.27% below 20. Trial 57 had 10.54% and 0.29%. A one-stop meter correction (59) had 0.15% and 11.13%, losing detail on shaded faces. The comparisons include changes to the sky and wall. All 2,901 frames of 61 had zero missing near draws and zero guard violations. Minimum adjacent draw retention from 24 s was 99.31%. This recording does not measure real-time cost.

### Lake Blanche morning, valley-view-0015

Reproduce the close view from trial 40 with the measured canopy tile directory
in STW_CANOPY_TILES and the Blanche v1 lake directory in STW_WATER_LAKES.

```sh
STW_GROUND_GRAIN=1 STW_STONE_MATERIAL=3 STW_BANK_BLOCKS=1 \
STW_TREE_SUN=1 STW_SLOPE_SKY=1 STW_MINERAL_BRDF=1 STW_STAND_CROWNS=0 \
STW_LAKES_SCENE=1 STW_LAKES_WIND=1.4,0.6 \
tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" --headless --no-hud \
  --forest --trees --shrubs --grass --materials analytic --micro --rock \
  --near-shadows --sky-vis --taa on --utc 2012-06-25T17:00 --size 1280x720 \
  --aod 0.05 --wb d65 --response dorf --no-vignetting --target-px 1.5 \
  --look balanced --path blanche-bank --shots 700 --warm 100 --shots-dir out/blanche-morning
```

The ground between individual blades was losing its micro relief because
grass alpha includes the whole grass region. Fade this mask back in over
6 to 16 m in the study. The explicit blade coverage still applies. Trial 39
vs 40 at 17 UTC changed 51.91% of the bank crop by more than 12 grey levels.
Trial 41 kept existing relief without additional grain. High-pass RMS
(Gaussian sigma 1 px, x=16..129, y=462..555) was 1.06, 5.60 and 4.19
in trials 39, 40 and 41. Contrast alone does not measure realism.
The bank and ridge geometry are bounded tests. No global streaming or
reference machine performance claim.

Outside either mesh study, STW_GROUND_GRAIN=1 restores the existing material
between resolved grass blades without adding geometry. With --micro --rock
it reduces the single scree recipe on level ground in proportion to the
grass share and lack of exposed rock. This is an interim approximation.
Scree composition still needs measured soil inputs. Snow keeps its own mask.
At 17 UTC on the morning path, trial 50 measured 9.096 vs 9.408 ms L40S
GPU p99 without and with the bank study, 748 samples per arm, peaks 39.911
and 40.192 ms. Clock ramp during startup, no desktop timing. These values
precede the silhouette tests.

### Sundial Peak from Lake Blanche (valley-view-0017)

The rising camera follows `--path blanche-sundial` for 20 s. Replace the
bank path in the morning command above. For the detailed slope study,
bake the 2020 USGS UTM 12N tiles 441_4494, 442_4494 and 441_4495
from the same 1 m canopy and bare ground measurements as the trees.

```sh
python apps/stw/tools/sundial_substrate.py "$STW_CHM1M" "$STW_DATA/derived/sundial-v1.bin"
export STW_SUNDIAL="$STW_DATA/derived/sundial-v1.bin"
```

The four channels represent likely scree, rough ground, tree cover and
survey support. These are estimates from geometry. The interpolation
tapers across missing survey edges. The Olympus and Sundial studies
share the texture binding, with Olympus taking precedence when both
paths are set. Use a fresh output filename if changing the bake.

For a normal-speed live replay, use `--step 1 --once` and
`STW_WARM_START=1` to load the opening view before the clock starts.
For an offscreen pacing check, use `--headless --input-script FILE --pace 60`
with a single `25 quit` event. Keep --record off for timing. The frame-locked
recording uses --step 2 at 50 fps. The same step doubles live playback speed.

Trial 71, exclusive L40S, 1920x1080, clear sky, 1.5 px terrain target.
The initial 32 frames took 616.8 ms to load before playback. In 1,161
present intervals the mean was 58.1 fps, p99 33.339 ms and max 33.431 ms.
30 crossed 1000/30 ms, none crossed 34 ms. This measures emulated
presentation with GPU waits. The desktop Dive gate remains untested.

For the distant trees, repack the three measured 2 m roof tiles into
a fresh directory and point the existing loader there.

```sh
python apps/stw/tools/sundial_crowns.py "$STW_CANOPY_TILES" "$STW_DATA/derived/blanche-crowns-v1"
export STW_CANOPY_TILES="$STW_DATA/derived/blanche-crowns-v1"
```

Each supported sample above 2.5 m keeps its surveyed position and horizon.
A six-sided crown with a porous skirt replaces the triangles stretched
between disparate heights. This approximates the canopy surface. The file
retains the original stem list for the handoff to individual nearby trees.

Trial 80 with the fuller crowns and reduced scree jointing, same L40S
replay as 71. At 1080p after 538.3 ms preload, 1,162 intervals averaged
58.15 fps. The 99th percentile was 33.352 ms, peak 33.413 ms. 27 exceeded
1000/30 ms, none exceeded 34 ms. Median P0 clock 2355/2520 MHz. Use as a
wall pacing check only. This does not certify the reference GPU budget.

Use `tools/gpu-lock --shared apps/stw/tools/blanche-live` for windowed
playback from the repository root. The pod has the versioned derived
inputs under STW_DATA. Set STW_TERRAIN_PAGES to the v4n page directory.
For a repeatable offscreen measurement use an exclusive lock, append
`--headless --pace 60 --input-script FILE --stats out/sundial.jsonl`
and supply a file containing `25 quit`. Count wall_ms after the first
frame, which has no prior presentation.

The launcher uses 2.25 px. Trial 85 at 60 Hz had no terrain request
overflow, down from 777 frames in 80. Median fallback draws fell from
9,859 to 21. At 1080p on L40S, 594.7 ms preload, 58.35 fps, 33.339 ms p99,
33.363 ms peak. 23 of 1,166 intervals exceeded 1000/30 ms. Trial 87 at
120 Hz saw two overflows. Check both pacing and residency on replay.

The follow-up path `blanche-crowns` tracks the 32.4 m return near
40.6034665 N, 111.6909005 W. It crosses 360 m and 190 m horizontal
range at roughly 4 and 9 s, approaching to 23 m. The live preset uses
the study's needle reflectance calibration (1.30, 0.66, 1.13).
Trees use a ray transformed into crown space. For the bank, four shadow
samples also estimate high cover, letting through 4% of direct light
where the blocker is more than 5 m along the light ray. This is a
proxy for transmission. The depth map cannot identify foliage or bark.

With STW_WARM_START=1, recordings also preload frame zero. The camera
meter settles separately during the last 22 of 32 loading frames. The
largest adjacent change of mean 8-bit luma across the opening 40 frames
fell from 22.36 in 92 to 0.83 in 95 (160x90 decode).

### Temporal checks on the Blanche bank

Run the live preset with `--path blanche-flicker` in place of
`blanche-sundial`, `--step 2 --frames 0:160` and 50 fps recording.
Use identical video settings across arms (1080p, CRF 15 here).
After 14 warm frames, measure adjacent 8-bit gray differences in the
720 by 165 patch at (815,765). With fixed caster LOD and default TAA,
the app used to flip the terrain normal when an adjacent depth sample
landed on a foreground branch. Keeping the orientation from terrain
(ADR 0028) reduced the fraction over 10 levels from 2.509% to 1.424%.
Mean fell from 1.200 to .853 and p99 from 20 to 13. The cliff control
at (680,90), 370 by 240, rose from .221 to .248 with p99 unchanged at 3.

For a moving check, record `blanche-sundial` frames 1810:2000 and
inspect the 1060 by 156 grass and soil patch at (680,914). Track an
8-pixel grid with 17-pixel Lucas-Kanade windows over three pyramid levels.
Reject tracks with at least half a pixel of forward-backward error.
From frame 16, absolute luma differences along accepted tracks fell
from 2.735 to 2.499, with jumps over 15 down from 1.01% to .81%.
Spatial high-pass RMS (Gaussian sigma 2) fell from 10.74 to 10.54.
These diagnostics include motion estimation and codec error.

### Trunk and ground checks, 2026-12-12

Tree sun depth is enabled with trees in this branch. Use STW_TREE_SUN=0
to isolate it. The shared ground resolve keeps a smaller receiver bias
for terrain and applies the near stem sky visibility to the diffuse sky
share of grass, rock and soil. The Blanche launcher also enables highlight
protection and a 1.75 TAA clipping gamma, experimental outside this path.
The root camera is `blanche-roots`. Use the same launcher settings and
replace the path. For a low inspection of the split trunk without forest
data, use `--trees --stand 40.699954,-111.909282,270,-4 --eye 0.40 --fov 48`.

On the L40S, 1080p offscreen at 60 Hz, trial 104 on the shore averaged
58.35 fps with p99 33.338 ms and 22 of 1166 intervals above 1000/30 ms.
Trial 107 on the approach averaged 55.44 fps, p99 33.341 ms and 60 of
997 late, with two terrain request overflows. Neither exceeded 34 ms.
These were intermediate builds. Median P0 clocks were 2205 and 2115 of
2520 MHz. The reference budget remains open.

### Windblown grains

The snowfall pass evaluates short flights from emitter addresses and
integrated wind travel. See `shaders/particles.slang` for the trajectory,
velocity and projected shutter footprint. Snow supplies release sites,
gust amplitude, lighting and life cycles in `shaders/snowfall.slang`.
There is no particle history buffer or respawn queue. Keep the swept bounds
in `src/snowfall.rs` conservative when changing the flight parameters.
The current trajectories approximate local slope and have no obstacle
collision or deposition feedback. Dust and spray have no emitters yet.

### Plane and live controls (valley-view-0020, 2026-12-13)

In the Wasatch launcher, **Fly** starts 1200 m above the terrain at 85 m/s. For a direct start run `STW_FRONT_FOV=68 layers/weather/front/play --plane --observer auto`. The camera cruises automatically. This is assisted sightseeing flight with bank-driven turns, independent gaze and a 35 m terrain floor. It does not model stalls, collisions with buildings or a cockpit.

| Control | Effect |
|---|---|
| X | Enter plane mode or stop in a hovering free camera. Launches below 100 m rise to 1200 m. |
| A/D, W/S or arrows | Bank left/right, climb/dive. Release to level. |
| E/Q, wheel or +/- | Raise or lower cruise speed from 25 to 360 m/s. |
| Hold Shift | Boost to four times the set speed, capped at 600 m/s. Release to return to cruise. |
| I | Toggle the flight guide with speed, target and height above terrain. Closing restores the prior HUD. |
| Z | Enter flight above the main local cloud deck. Hold the same heading. A thin upper layer may still be overhead. |
| Click and move mouse, Space | Look around, recenter. Esc releases the pointer for launcher controls. |
| F | Land at walking height, or switch from walking to free camera. |
| Y | Cycle forecast, clear, broken clouds, snow, rain. |
| 1 through 7 | Sunrise, noon, golden hour, sunset, civil twilight, nautical twilight, night. |
| T/G, Shift+T/G, R | Forward/back 30 minutes, 5 minutes with Shift, cycle clock rate. |
| H, F9 | HUD, record clip in launcher sessions. |

The live weather control changes cloud cover and airborne precipitation on the Wasatch preset. It uses existing cloud and snowfall passes. Ground snowpack and wind still follow the dated simulation. Returning to Forecast releases the overrides. Launcher stdin commands are `plane`, `guide`, `cloudtop`, `time 0` through `time 6`, and `weather 0` through `weather 4` in the order above.

Flight 18, 6 s unpaced headless Wasatch cruise at 1920x1080 on the L40S, exclusive GPU, no desktop. Mean 59.76 fps, wall p99 33.00 ms, 2 of 358 frames over 33.33 ms. Warm GPU p99 8.48 ms at 2520 MHz. This does not clear the reference Dive gate. Flight 17 exercises the controls and exposure in the gallery.

### Orbit desktop launcher

Run `tools/wasatch-launcher` with system Python 3, PyGObject, GTK 3 and
WebKitGTK 4.1 with WebGL 2. Set `STW_BIN` to an existing live player if it is
outside `target/release/stw`. For an installed copy, keep the tools and
`layers/weather/front/play` in the same relative layout and set `STW_ROOT` to
the engine checkout. The player runs through the shared GPU lock. FFmpeg is
optional for recording. See [DESIGN.md](../../DESIGN.md) for gestures.

Keep these three files under `$STW_DATA/derived/launcher-preview/` (default
data root `/data/stw`). The launcher reads them offline. Never commit the data.

| File | Source |
|---|---|
| may.jpg | [NASA Blue Marble May 2004](https://svs.gsfc.nasa.gov/12564/), equirectangular, 4096 × 2048 |
| clouds.jpg | [NASA Blue Marble cloud mosaic](https://science.nasa.gov/resource/blue-marble/), Reto Stöckli and Robert Simmon, 4096 × 2048 |
| countries.geojson | [Natural Earth 1:110m countries](https://www.naturalearthdata.com/downloads/110m-cultural-vectors/110m-admin-0-countries/), NAME_EN, WGS84 |

Select Millcreek or click a point to launch on May 10, 2012. The clock follows
the selected solar time. Clouds use the installed ERA5 21 UTC snapshot.
Regional vegetation and snow are enabled from 39 to 42° N, 113 to 110° W.
Elsewhere terrain detail depends on installed coverage. The five older Wasatch
views keep their original dates, lighting and weather until overridden.
Use the sliders button next to Fly to choose window size, lens, focus, HUD or
recording. The default window and render size are 1920 × 1080. Display
preferences and session logs live under `$XDG_STATE_HOME/stw` (usually
`~/.local/state/stw`). Live controls appear on the first presented frame.

For a software WebGL check, run `python3 tools/wasatch-check.py` with
Playwright Chromium installed. Pass a fresh PNG path to export the 512 px
icon instead. Install it under the user icon theme as
`hicolor/512x512/apps/world.simulate.Wasatch-earth-v1.png` and set the
desktop entry's Icon to the basename without the extension. Use
`world.simulate.Wasatch` for StartupWMClass.

For the sunrise pass use `STW_FRONT_VIEW=cloudrise STW_FRONT_FOV=68 layers/weather/front/play --plane --observer auto`. The preset starts facing southeast at about 6090 m ellipsoidal height. Z resets to the local cloud deck with a slightly steeper downward view. Flight 25 shows the guide and boost. Flight 29 uses Z at sunrise.

Flight 26, 7 s accelerated cruise at 1920x1080, L40S with exclusive access, 2520 MHz warm, no desktop. Mean 42.73 fps, wall p99 31.03 ms, warm GPU p99 17.99 ms. Flight 27 averaged 62.28 fps with four-way far interleaving, rejected for visible lines in flight 28. The 10 ms gate remains open.

### Creative flight (valley-view-0023, 2026-12-13)

Press M from any live view, or double-tap Space within 300 ms while walking. WASD travels level at any pitch. Space climbs, Shift descends, releasing brakes to a hover. Wheel or +/- adjusts speed by 1.6x per step from 0.5 m/s to 100 km/s, starting at 10 m/s. Hold Ctrl to double it (up to 200 km/s). I shows controls. M or double Space restores gravity, F lands immediately. X switches to plane controls.

Flight 35 held 1692.2484 m ellipsoid height at samples 121 and 211 through a downward pitch and boost. Terrain clearance still takes priority on rising ground.

### Walking in valley rain (valley-view-0024, 2026-12-13)

Choose **Launch settings > Start > Valley rain**, then **Launch world**. Hold Ctrl with WASD for walking pace, release Ctrl to jog, hold Shift to sprint or C to crouch. The eye follows distance travelled, with lift filtered by the existing eye spring. Full crouch and stationary views have no gait lift.

Use the weather selector or Y to clear the storm. Wet patches fade over time. Rain in the original winter scene preserves the snowpack. The autumn start has no snow field, so switching to Snow there changes airborne precipitation only.

Replay the close view from the repository root after a release build.

```sh
STW_FRONT_VIEW=rain STW_FRONT_FOV=51 tools/gpu-lock --shared layers/weather/front/play --observer auto --headless --size 1920x1080 --pace 30 --input-script layers/weather/front/rain-crouch.txt
```

For the seven-second walk use FOV 68 and `rain-walk.txt`. For the modelling assumptions and measurements see [weather](../../layers/weather/README.md#valley-rain).

#### Valley soil and impact follow-up

Valley rain sets `STW_FIELD_SOIL=1` at launch. The ground mix persists if the weather clears. It selects the existing ray-intersected terrain-micro grains with a maximum size of 62.5 mm, retaining the soil crumbs and sand. The summit study `STW_COARSE_TALUS` takes priority. This is a scene-wide evaluation recipe, so flying out of the valley in this session still uses that mix. Choosing Rain from another start changes precipitation without replacing that start's geology.

The close camera samples grain and rain detail at the micro-surface ray hit. Short impact highlights on wet grains fade above 5 mm per pixel. Broader ripple slopes contribute in the pools. The impacts have deterministic ground addresses and time phases. They are statistical, with no one-to-one matching to airborne drops.

### Valley shower camera trial (2026-12-13)

Run `STW_FRONT_VIEW=rain layers/weather/front/play`. The preset selects `--look field --look-wb .79` with the AgX base, +0.95 stops, power 1.12 and saturation 1.06. West overlook uses the same look. Winter starts still select balanced. [Camera comparisons](../../docs/research/valley-rain-camera.md) include the neutral and underexposed trials. The rain veil averages three raised cosine lobes squared along each view ray. Upper-level drift repeats every 4096 seconds. Surface gusts still affect nearby drops. There is no cloud-to-rain mass coupling in this trial.

Choose **Launch settings > Start > West overlook** for the uphill start. To replay the downhill turn use the following command.

```sh
STW_FRONT_VIEW=west STW_FRONT_FOV=51 tools/gpu-lock --shared layers/weather/front/play --observer auto --headless --size 1920x1080 --pace 30 --input-script layers/weather/front/rain-west.txt
```

### Understory overlap regression

When changing plant shading, check the left slope at West overlook with both grass and shrubs, then remove each individually. The projected shrub layer includes ground between crowns. The material resolve now fades that estimate where local grass covers the ground, then restores it over 15 to 36 m. Partially covered blades retain their share in front of projected shrubs and conifer stands. Use the same shrub cover for wet soil, litter and runoff. See the [comparison and replay](../../docs/research/valley-rain-camera.md#overlap-between-explicit-plants-and-the-thicket-pass).

### Regional Wasatch front

With `--clouds --clouds-snapshot wasatch-east` the observer loads the cached era5-2012-06-25T18 background, then inserts the idealized storm locally. The log reports the selected background. A missing snapshot or mismatched calibration yields clear skies outside the study area and a warning. The loader skips a global calibration solve in that case. The June analysis supplies spatial variety outside the event, independent of the observer date. See [ADR 0070](../../docs/decisions/0070-regional-front.md).

### 2026-12-13, rain beneath the Wasatch shelf

With the wasatch-east snapshot, the wet launcher starts 900 seconds into the advancing storm, independent of the sun clock. The dry forecast still starts before its arrival. Local precipitation fades as the eye climbs into the source deck. The fly-in uses a geographic transition to the background data, so the cloud field does not switch at a camera altitude. See the [rain and orbit measurements](../../docs/research/wasatch-storm-descent.md).

### Surface wind walk, 2026-12-13

Use `STW_FRONT_VIEW=wind STW_FRONT_FOV=55 tools/gpu-lock --shared layers/weather/front/play --observer auto` for the autumn field at 1.3 m. Its initial easterly movement is 10 m/s east and 2 m/s south. Set `STW_WIND=0,0` to inspect calm, or `STW_WIND=-10,2` to reverse the mean before starting. The first value is eastward speed, the second northward. The other presets keep their forecast wind unless overridden.

Grass, shrubs and trees filter the airborne gust over 0.12, 0.38 and 1.15 seconds. Snow and loose soil use the integral of the along-wind gust for flight distance. Changing the mean never changes the procedural plant identities. This is a prescribed surface wind. It does not override upper-level cloud winds or lake spectra. See [ADR 0074](../../docs/decisions/0074-surface-wind.md) and the [weather log](../../layers/weather/README.md).

### 2026-12-13 | Steep banks
With STW_GROUND_GRAIN=1 and --rock, generic steep faces retain actual grass blades while reducing aggregate cover in the gaps. Earth-fixed fracture relief and rock chroma use existing material inputs. See water-motion-0013 for comparisons and timing limits.

### 2026-12-13 | Nearby ridge shadow scheduling
The horizon feed fills the camera column from coarse to fine before the surrounding ring, with the same upload and generation caps. The early mixed-light close view moved from 0.3314 to 0.0071 mean absolute sun visibility error. The wider view was unchanged at 0.3437. See water-motion-0013 for warmup, exposure lag and timing limitations.

### 2026-12-13 | River block placement
For STW_RIVER_BLOCKS, the segment grade limits loose stone support at a fall and determines the local wet line. The transport estimate still uses reach slope. At the upper landing the count of large dark blue silhouettes in the comparison crop fell from three to zero. See water-motion-0013.

### 2026-12-13, valley-view-0028

The river study now samples embedded bedrock separately from loose stones. Their candidates occupy disjoint hash ranges at levels 22 to 24. Keep the loose stone slope limit. The added faces run along the contour, lose height toward the center of the current and use a joint field evaluated from ECEF metres. A negative fourth reflectance component identifies wall geometry. For those faces the unused water plane stores the center relative to the integer origin, stored in the three spare words after the indirect draw arguments. The working set still requires STW_RIVER_BLOCKS. The same implementation applies at any selected river. See docs/research/water-motion-0013.md for 600 to 637. Main cliff count 9502 before, 24212 with the small fragments, 15090 after pruning. Sparse fragments on a near-vertical wall remain a weakness.

### Local cliff continuity, valley-view-0029

The local ground material and outcrops now share wall_fracture. River ribs use a dipping course with slope-dependent projection. The left bank p90 fell from 184 to 159 with fine contrast 13.63 to 13.58. This reduces the pale flecks. Large foreground edges still read as straight slabs. L40S measurements and masks are in docs/research/water-motion-0013.md. Reference timing is open.

### Chipped river outcrops, valley-view-0030

In the river study, stones over 42 cm long semi-axis use 184 triangles instead of 46. The closed mesh has 94 distinct vertex IDs including one per undirected edge. The two indirect draws read disjoint slices of the sorted array. Both eye and sun passes use the same vertices. Size determines the split at load so crossing a camera distance cannot switch a nearby silhouette. No additional per-stone storage.

Wall instances now store a bank distance in metres and an ECEF gradient in the water plane slot. Compute the gradient at load with two 25 cm offsets. The frame carries the fractional ECEF origin in the padding after the second indirect draw. Loose clasts retain their original plane. The film follows a local tangent to the bank. Near a tight bend or an aerial jet the approximation may miss the actual edge.

### Intermediate impact, valley-view-0031

The last retained waterfall geometry is 0a2b52ff. Trial eee8d509 pulled projecting edges toward the bank, increasing the largest dark wedge at the upper impact from 272 to 687 pixels. The branch restores the prior geometry. See [the diagnostic views and measurement](../../docs/research/water-motion-0013.md#intermediate-impact-680-to-685). The contact artifact remains open.

### Orbit launcher checks, 2026-12-14

The local WebKit view uses an in-memory document and two separate JPEG
resources under `orbit://earth/`. Only the standalone check and icon export
embed the JPEGs. Keep the image files under the data root. The launcher
requires no server.

| Launcher check | Before | After |
|---|---:|---:|
| Initial HTML bytes, excluding separate image requests | 4,193,520 | 277,414 |
| HTML preparation, median of 15 alternating local calls per version | 45.0 ms | 23.8 ms |
| Animation callbacks requested in 2 seconds after selection settled | 120 | 0 |
| Opening shader pixel bounds at 1920 × 1080 | 2,073,600 | 633,616 |

The HTML measurement times Python markup and encoding only. The callback
and pixel counts use software WebGL with reduced motion. Validation included
the installed shortcut, a 1080p Millcreek first frame and a clean stop. These
measurements do not establish a change in player startup time or FPS.
See the [launcher gallery](../../gallery/2026-12-14/orbit-polish/index.md).

### Launching outside the Wasatch (terrain-0046, 2026-12-14)

Click Earth or enter signed latitude, longitude. Choose **Fly** for Plane, or use its arrow to choose **Creative**. Both start about 2,250 m above ground by default. Try **Saved views → Himalaya west** for the range, **Khumbu Himal** for a close approach, **Yosemite Valley** for granite cliffs or **Mount Fuji** for a volcanic cone. The **Alps** shortcut looks east along the range. The mountain views use individual headings and start 1,450 to 3,250 m above ground. **Sahara** and **Cape Town** exercise satellite coverage. M switches Creative on or off, X toggles Plane and I opens the guide. The Wasatch keeps its existing presets.

A first visit downloads and builds a local patch before the player starts. Detail decreases as you leave it. The desktop session log reports coverage. See [World flight](../../docs/research/world-flight.md) for installation, data credits, cache behavior, comparisons and limits.
