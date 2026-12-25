# Layer: Flight camera (`flight-camera`)

**Maturity:** M1 (Specced; crate `stw-flight-camera` implements playback and the speed model, not yet wired into an engine Dive, so not M2)
**Bands:** all (B0 to B6)
**Depends on:** `core-coords` (f64 ECEF, local frames, sim clock), `planet-shape` (ellipsoid, geodetic conversion), a nearest-surface distance query (from `terrain` at B0 to B4, from the hero object at B5 to B6; see Inputs)
**Depended on by:** `render-core` (view and projection), `streaming` (predicted poses for prefetch), `bench` (path playback), `camera-optics` (FOV, focus distance), `app` (interactive flight)

## Purpose

Moves the viewpoint from orbit to micrometres: the speed model, interactive controls, and deterministic playback of recorded camera paths. It publishes one camera state per frame (f64 pose, FOV, near plane, distance to surface, speed) and short-horizon predicted poses. It is **not** responsible for coordinate frames and precision (`core-coords`), exposure, lens, depth of field or microscope look (`camera-optics`), or the content of the bench's paths (the path *files* belong to `bench`; this layer owns the path *format* and its evaluator).

## Decision: speed model (resolves ARCHITECTURE.md open question 1)

**Recommendation: speed proportional to distance from the nearest surface, `v = k * d`, with a cap on `v / d` (the load), not on `v`. "1000 mph" becomes one stress segment on the bench, not a speed limit.**

The two options in ARCHITECTURE.md section 11 are both wrong as written:

1. **Constant 1000 mph (447 m/s) cannot be The Dive.** From 10,000 km it takes 22,370 s (6.2 hours) to reach the ground; even from ISS altitude (420 km) it takes 16 minutes. At orbit nothing on screen visibly moves. The README's line "you fly toward North America at a thousand miles an hour" describes a feeling, not a speed.
2. **"Proportional, capped at 1000 mph" (the current default) is just as broken.** With any rate that makes the dive watchable (k = 0.46 /s, below), `k * d` exceeds 447 m/s at every distance above 971 m. The cap would bind across all of B0 to B2 and turn the orbital descent back into the 6-hour flight of option 1.

What actually governs cost is `v / d`. Research 02 ("churn per second is about v / d") and ARCHITECTURE.md section 4 both say so. S1 measured it: at 447 m/s and 100 m (v/d = 4.47 /s), terrain needed 192 new clusters per frame (p50) and 0.035 ms of generation ([S1](../../spikes/s1-live-geometry/README.md)). Perception follows the same quantity: observers judge self-motion speed mainly from global optical flow rate, speed divided by eye height ([Larish and Flach 1990](https://doi.org/10.1037/0096-1523.16.2.295)). So the speed model limits `v / d`.

| Constant | Value | Source / reasoning |
|---|---|---|
| Default rate `k` (interactive and The Dive) | **0.46 /s** = one decade of distance per 5 s | 12 decades (10^7 m to 10^-5 m) in 60 s, the Dive length proposed in research 04 section 6. For comparison, Eames' *Powers of Ten* (1977) moves one decade per 10 s (k = 0.23 /s) |
| Load cap `R_max` on `v / d` | **4.47 /s** (initial) | Exactly the S1 stress case (447 m/s at 100 m), the highest load measured so far. It is a tunable constant, to be raised when the bench shows generation headroom (S1 used 2% of the 1.5 ms generation line for terrain; grass and trees are unmeasured) |
| User range for `k` | 0.046 /s to `R_max`, scroll steps of x1.25 | Slowest: one decade per 50 s for inspection |
| Distance floor `d_min` | 10 um | Bottom of B6 (ARCHITECTURE.md section 3) |

Consequences you can check:
- At ground level (eye height 1.7 m) the cap allows 7.6 m/s, a run. Skimming grass at highway speed (30 m/s at 1.2 m, v/d = 25 /s) is 5.6x over the cap: the bench has to show headroom before that is allowed.
- The Dive at k = 0.46 /s passes 1000 mph once, at d = 971 m. The bench stress path still flies 1000 mph at 100 m on purpose (see below), at 9.7x the Dive's load.

## What reality looks like

Real moving observers expressed as `v / d` (speed over height above the surface), the quantity this layer limits:

| Observer | Speed | Height | v / d | Source |
|---|---|---|---|---|
| ISS | 7.66 km/s | 420 km | 0.018 /s | NASA ISS facts (orbital speed about 28,000 km/h) |
| Airliner cruise | about 250 m/s | 11 km | 0.023 /s | Typical Mach 0.78 to 0.85 at FL350 |
| *Powers of Ten* zoom | n/a | n/a | 0.23 /s | Eames 1977: factor 10 per 10 s |
| **The Dive (proposed)** | 0.46 * d | any | **0.46 /s** | This spec |
| Walking | 1.4 m/s | 1.6 m eye height | 0.9 /s | Typical preferred walking speed |
| Low-level military jet | about 230 m/s (450 kt) | 76 m (250 ft, UK low-flying minimum) | 3.0 /s | UK MOD low-flying system limits (UNVERIFIED exact figures) |
| **Bench stress case** | 447 m/s | 100 m | **4.47 /s** | ARCHITECTURE.md sections 1 and 4; S1 |
| Car on a highway | 30 m/s | 1.2 m eye height | 25 /s | Drivers look far ahead; the near ground is a blur |

Other physical facts the layer must respect:
- 1000 mph is 447 m/s, 4.47 m per frame at 100 FPS (ARCHITECTURE.md section 1).
- The precision scheme it feeds is verified: anchor-relative f32 with f64 camera keeps on-screen error at 3.4e-4 to 6.0e-4 px from 10^7 m to 10^-5 m, with a reversed-Z infinite projection and a near plane at 5% of height ([S0](../../spikes/s0-first-light/README.md)).
- Distance to the nearest surface is not altitude. Over Twin Peaks (Broads Fork, 3,453 m, 40.5958 N 111.7311 W, research 03) the surface is 2.1 km above the valley floor (about 1,300 m). Bands are keyed by distance to the surface (ARCHITECTURE.md section 3).
- Terrain distance can jump: flying off the Wasatch front, the ground drops by 1.5 to 2 km within a few hundred metres. `v = k * d` would multiply speed by 5 to 10 in under a second unless `d` is filtered (see speed model below).

## Representation per scale band

Speeds at the Dive rate k = 0.46 /s, and at the load cap R_max = 4.47 /s. Time in band is for the full 60 s Dive.

| Band | Distance d | v at k = 0.46 /s | v at cap | Time in band | Near plane (0.05 d) | Pose frame | Handoff to next band |
|---|---|---|---|---|---|---|---|
| B0 | 10,000 km to 200 km | 4,600 km/s to 92 km/s | 10x | 8.5 s | 500 km to 10 km | ECEF, anchor-relative (S0) | `d` switches from ellipsoid height to terrain-surface distance once terrain is resident; no visible change because both agree within the DEM error at this range |
| B1 | 200 km to 10 km | 92 km/s to 4.6 km/s | 10x | 6.5 s | 10 km to 500 m | same | none needed; continuous |
| B2 | 10 km to 1 km | 4.6 km/s to 460 m/s | 10x | 5 s | 500 m to 50 m | same | none needed; Dive passes 1000 mph at 971 m |
| B3 | 1 km to 100 m | 460 to 46 m/s | 4.5 km/s to 447 m/s | 5 s | 50 m to 5 m | same | none needed; stress segment lives at the B3/B4 edge |
| B4 | 100 m to 1 m | 46 to 0.46 m/s | 447 to 4.5 m/s | 10 s | 5 m to 5 cm | same | `d` source switches from terrain query to the hero object's query when `core-coords` promotes a hero frame. The f64 pose is re-expressed in the hero frame with no jump (metric `flight.frame_switch_jump_px`) |
| B5 | 1 m to 1 mm | 0.46 m/s to 0.46 mm/s | 10x | 15 s | 5 cm to 50 um | hero object local frame (`core-coords`) | none needed; same hero frame |
| B6 | 1 mm to 10 um | 0.46 mm/s to 4.6 um/s | 10x | 10 s | 50 um to 0.5 um | hero frame, possibly re-centred | terminal; `d` clamps at 10 um |

## Speed model and controls (interactive)

```
d_raw      = nearest_surface_distance(position)          // input query, metres, f64
d_eff      = d_raw                                        if d_raw < d_eff_prev   (drop instantly: safety)
           = d_eff_prev + (d_raw - d_eff_prev) * (1 - exp(-dt / 0.5 s))   otherwise (rise smoothly)
d_eff      = max(d_eff, 10 um)
speed      = min(k, R_max) * d_eff                        // k eased over 0.25 s when the user changes it
velocity   = speed * input_direction (unit, from keys/mouse; zero when idle)
step       = velocity * dt, shortened so d(position + step) >= 10 um        // floor clamp, below
```

Approaching a surface at `v = k * d` decays exponentially, so the camera never touches it, but it does pass below 10 um: from 1 m at k = 0.46 /s it reaches 10 um after 25 s, and `max(d_eff, 10 um)` keeps a non-zero speed there, so without a clamp the camera tunnels through the floor at 0.45 um per frame. The implementation clamps the step: if |step| <= d_raw - 10 um nothing can go wrong (the query is a distance, so it is 1-Lipschitz; no extra query); otherwise it queries the target point and shortens the step to land on 10 um (it may stop up to one frame's step, 4.5%, above it). This is the only "collision" logic. The query contract therefore requires a true distance or a lower bound of it; a vertical height above a heightfield is not 1-Lipschitz at cliffs.

Per frame the camera queries d at its current position, publishes the state (so the near plane uses this frame's d), then moves. Fixed dt = 0.01 s. Rotation is mouse-look (yaw, pitch, roll about the camera axes); roll is levelled to the local up vector unless the user disables it. Inputs are sampled once per frame; the camera has no wall-clock dependence (rule 3). In playback the sim clock is frame N at t = N / 100 s (research 04 section 4).

## Path format and playback (`stw.path/1`)

Path files live in `bench/paths/<name>.path.toml` (owned by `bench`). This layer parses and evaluates them. A path is a list of segments; each segment is one of two kinds:

- `orbit`: keyframes `{ t, target = [lat_deg, lon_deg, h_ellipsoid_m], range_m, heading_deg, pitch_deg, roll_deg, fov_y_deg }`. Camera = target + range along minus the view direction. `ln(range)` is interpolated with a monotone cubic (Fritsch-Carlson, no overshoot), so a dive is linear in log distance like S0's. Target moves by Catmull-Rom in ECEF with time knots (see below). Heading and pitch are in the local frame at the target.
- `fly`: keyframes `{ t, position = [lat_deg, lon_deg, h_ellipsoid_m], heading_deg, pitch_deg, roll_deg, fov_y_deg }`. Position by Catmull-Rom in ECEF with time knots; heading and pitch in the local frame at the camera. Constant-speed segments are written as keyframes every 1 s with exact spacing.

Orientation: heading (unwrapped, shortest turn), pitch, roll and FOV each by a monotone cubic over the keys, then one rotation built from them. All evaluation is f64; the pose for frame N is a pure function of (path file bytes, N). Format details (TOML layout, validation) are in `src/path.rs`; fixtures and their generator are in `testdata/`.

Joins: segment i+1 starts at exactly segment i's end time. The loader rejects a join whose position gap exceeds 1e-6 of the camera's height above the planet (1e-6 rad, about 0.001 px on screen) or whose velocity differs by more than 1e-6 of the larger speed. A segment may declare `velocity_break = true` to skip the velocity check (position is always checked).

Changed from the first draft of this spec (2026-12-10, flight-camera-0002), with reasons:
- **Time knots, not centripetal knots.** With explicit key times, centripetal (sqrt-chord) knots make d(position)/dt jump at every key whose time spacing is not proportional to sqrt(chord): velocity would be discontinuous inside a segment, the property the loader enforces between segments. Time-knot Catmull-Rom is C1 in time; two keys give exact constant velocity.
- **Per-angle monotone cubic, not slerp.** Slerp between keys has an angular-velocity jump at every key. In an orbit segment the camera sits at `range` from the target, so that becomes a position velocity jump of range x delta-omega, kilometres per second at 10^7 m. Angles also cannot overshoot their keys. Cost: heading is degenerate only for display at pitch +-90 (heading then sets the image rotation, which is well defined).
- **`velocity_break`.** Every golden path in this spec violates the "position and velocity" join rule as written: a hover followed by a log-rate dive jumps from 0 to 0.46 x 10^7 m/s, and the stress path's approach ends at 176 m/s (stand-in) going down before 447 m/s level. Either a path eases in (the Dive fixture does: a first interval that drops only 0.02 decades gives the monotone cubic a zero start slope) or it declares the cut.

### The bench stress path: `stress-1000mph-100m`

This is the definition `bench` uses (bench/README.md links here):

| Segment | Frames (100 FPS) | Motion | Scored as |
|---|---|---|---|
| warm | 0 to 299 (3 s) | hover at 30 km above the start point, nadir view | excluded (clock and cache warm-up) |
| approach | 300 to 1,299 (10 s) | `orbit` dive from 30 km to 100 m AGL at log rate (2.48 decades in 10 s) | `approach` |
| **stress** | 1,300 to 2,299 (10 s) | `fly`: **100 m above the terrain low-passed with sigma 100 m, speed = R_max x AGL (v/d = 4.47 /s, mean 447.0 m/s, 430 to 465 m/s)**, heading 180 deg (south), pitch -15 deg, FOV 60 deg vertical; 4.46 km | `stress` |
| exit | 2,300 to 2,599 (3 s) | S1's exit: 447 to 0.5 m/s and 100 m to 2 m AGL, log-linear (open question 6) | `exit` |

- Start of the stress segment: 40.700 N, 111.960 W (Salt Lake Valley floor, west of the Jordan River). Checked (`flight-camera-0004`): GLO-30 along the track is 1,295.7 to 1,336.9 m (EGM2008), inside the 1,280 to 1,400 m band, so the start stays.
- AGL is baked by `bench/tools/bake_stress_path.py` into `bench/paths/stress-1000mph-100m-glo30.path.toml` (`planet = "wgs84"`; ellipsoidal heights = GLO-30 + EGM2008 N, N about -17.1 m here; keys every 0.05 s). AGL at runtime is measured and logged, never assumed. Accept AGL within 100 +/- 10 m on the engine's own terrain.
- **Spec change (`flight-camera-0004`): speed follows AGL.** GLO-30 is a surface model (roofs, trees), rough at 30 m posts. Level flight at a constant 447.04 m/s cannot hold both bands: smoothing the heights enough to keep the camera steady leaves AGL swinging by up to 4.6% (v/d error 2.5 to 4.6%), and following the DSM closely needs vertical speeds up to 130 m/s (a visible shake). So heights are the terrain low-passed with a Gaussian of sigma 100 m plus 100 m, and speed is `R_max x AGL` at every key. v / d therefore stays at the cap (measured worst 1.06%) while speed averages 447.0 m/s (430 to 465). "1000 mph at 100 m" holds as a mean; the load, which is what the bench stresses, is exact.
- v / d on the stress segment is 4.47 /s, the current `R_max`, so playback is exactly at the cap.
- Sun: 2026-06-21 18:00 UTC (local noon MDT, high sun), so shadows are short and the run measures geometry and generation load, not shadow cost. A low-sun variant can be added later as a separate path.
- Before real terrain exists (Phase 1 start) the same path runs over the procedural S1-style terrain with `h` taken relative to it; the scorecard records which terrain source was used.

### Phase 1 Dive path: `dive-orbit-to-valley`

`orbit` segment, target Twin Peaks (40.5958 N, 111.7311 W), range from 10^7 m to 2 m above the summit at k = 0.46 /s (6.7 decades, 33.5 s), pitch easing from -85 deg to -20 deg. Plus 3 s warm-up hover. Draft fixture: `testdata/dive-orbit-to-valley.path.toml` (43 s with ease-in and ease-out; bench-0003 owns the real file). Two findings from it: (1) "2 m above the summit" and "range 2 m" differ: at pitch -20 deg a 2 m range is 0.68 m above the summit. (2) The Dive's v/d is not k: `k` applies to range, d is height, so v/d = k / sin(-pitch), 0.5 to 0.8 /s as the pitch flattens (would be 1.34 at -20 deg). The full `dive-orbit-to-grass` (to 10 um, 60 s) extends the same segment when B5 and B6 exist.

## Inputs

- `core-coords`: `WorldPos` (f64 ECEF), local frame ids and transforms (`frame_of(pos)`, `to_frame(pos, frame)`), sim tick (u64 frame index; t = N / 100 s).
- `planet-shape`: WGS84 geodetic to ECEF and back; local up vector.
- Nearest-surface query: `fn nearest_surface_distance(pos: WorldPos) -> Option<f64>` (metres), CPU-callable, at most 0.1 ms per call, answered from resident data (never blocks on generation). `terrain` provides it at B0 to B4 from its coarsest resident node; the promoted hero object provides it at B5 to B6. If no answer, fall back to height above the ellipsoid. Neither layer is specced yet; this is the contract this layer asks them for.
- Path files from `bench/paths/`.
- Input events from `app` (keys, mouse deltas, scroll).

## Outputs (contract)

```rust
pub struct CameraState {
    pub frame_index: u64,          // N; sim time t = N / 100 s
    pub position: WorldPos,        // f64 ECEF, metres
    pub orientation: DQuat,        // f64, camera-to-ECEF; -Z forward, +Y up
    pub fov_y_rad: f32,            // vertical FOV; default 60 deg
    pub near_m: f64,               // 0.05 * d_eff (S0); reversed-Z, infinite far
    pub d_raw_m: f64,              // nearest-surface distance this frame
    pub d_eff_m: f64,              // filtered distance used for speed and near plane
    pub d_source: DistanceSource,  // Ellipsoid | Terrain | Hero(object id)
    pub velocity: DVec3,           // f64 ECEF, m/s
    pub v_over_d: f64,             // |velocity| / d_eff, 1/s; <= R_max in interactive mode
    pub band: Band,                // B0..B6 from d_eff (ARCHITECTURE.md section 3 thresholds)
    pub band_blend: f32,           // 0..1 inside a band overlap zone
    pub mode: CameraMode,          // Interactive | Playback { path_id, segment }
}

pub trait CameraPrediction {
    /// Predicted pose at frame_index + frames_ahead (1..=60). Exact in playback,
    /// constant-velocity-in-log-distance extrapolation in interactive mode.
    fn predict(&self, frames_ahead: u32) -> CameraState;
}

pub fn evaluate_path(path: &PathFile, frame_index: u64) -> CameraState; // pure, deterministic
pub fn pose_hash(states: &[CameraState]) -> u64;                        // FNV-64 over f64 bit patterns
```

**Implemented (`flight-camera-0005`):** `predict::{CameraPrediction, PathPrediction, LogRatePredictor}`. `PathPrediction { path, surface, frame }` is exact (it evaluates the path at N + n). `LogRatePredictor` takes every published state through `update(&state)` and extrapolates at constant d ln(d)/dt (from the last two states) with velocity scaling alongside d, `p(t) = p0 + v0 (e^(r t) - 1) / r`, orientation at the last frame's angular velocity; exact for held input under `v = k d` (unit test). Horizon clamped to 1..=60 frames.

Guarantees: `evaluate_path` is bit-identical for the same file and frame on any machine (pure f64 CPU math, no FMA-sensitive library calls in the hot path). `v_over_d <= R_max` in interactive mode. `near_m` never exceeds 0.05 * d_eff. The view matrix uploaded to the GPU is built by `render-core` from `orientation` only (no translation, S0); positions are camera-relative via `core-coords`.

### Jumps

A jump is a camera that moves without flying: F1 to F8, the cloud key, landing, `--poses`, a list of stills. Who takes notice, read in the merged code of 2026-12-25:

(The two tests named here had not run when this was written.)

| Follower of the camera | Notices a jump by |
|---|---|
| `Controller` (drawn pose, speed) | `steps = None` in every jump; test `a_jump_leaves_nothing_of_the_old_place` |
| `LogRatePredictor` (streaming requests) | itself: moved further than its distance to the ground; test `a_jump_leaves_no_rates_behind` |
| TAA history, clouds history | `taa_reset`, or 1 km and 50 km in one frame |
| Near shrubs, wetland plants | themselves (96 m, 40 m): placed again before the frame is drawn |
| Snow tracks, cloud clipmap, wind heights, regional albedo | themselves |
| Exposure | `eye_reset`, set by F1 to F8 and stills, not by the cloud key or landing |
| Far conifer map | only `restart_scene` (stills); live it stays at the old place until a worker is done and 50 upload frames are over |
| Near-terrain shadow pages, wind epoch | wind epoch: only `restart_scene`; shadow pages: no one, the old plan is finished first |
| Broadleaf, grass, flowers, alpine ground | no one: the old window stays until the worker is done |

## Budgets

- GPU time: **0 ms** (CPU only).
- CPU: at most 0.05 ms per frame on the main thread for update plus prediction, excluding the distance query (which is charged to its provider, at most 0.1 ms).
- VRAM: 0 MB. RAM: under 1 MB (paths are small).
- Disk: 0 (path files live in `bench/`).
- Indirect cost it controls: the generation and streaming load of every other layer scales with `v_over_d`. That is why `R_max` exists and why raising it needs a bench result.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `flight.pose_hash_stable` (determinism, physics/data class) | `dive-orbit-to-valley`, `stress-1000mph-100m`: evaluate twice in separate processes, and on llvmpipe CI vs the reference machine | identical hash, 100% | identical: 2 processes, and debug vs release vs `target-cpu=native` builds (x86_64, FMA available), on the draft fixtures (Dive `3ec2406d1defd301`). Not yet other OS/arch. llvmpipe is irrelevant: CPU only |
| `flight.stress_v_over_d_err` (data accuracy) | `stress-1000mph-100m`, stress segment | measured v/d within 4.47 /s +/- 2%, AGL within 100 +/- 10 m | **GLO-30 bake: 1.06%, AGL 96.2 to 103.9 m** (`examples/stress-agl.rs`: WGS84 from `stw-planet-shape`, raw GLO-30 posts bicubic, planet-shape's EGM2008; bilinear posts 0.85%; true nearest distance down to 93.7 m, v over that 7.9%). Engine-equivalent terrain: rerun when `terrain` exists. Earlier stand-in over flat 1,300 m: 2.3e-5 |
| `flight.v_over_d_max_interactive` | scripted input replay `bench/scenes/flight-camera/cliff-dive.input` (full throttle off the Wasatch front, then into the valley floor) | max v/d <= R_max = 4.47 /s; speed ramp after the cliff edge reaches 63% in 0.5 +/- 0.05 s | 4.47 /s (at the cap, + 2 ulp rounding); 63.2% in 0.50 s; floor held at 10.1 um. Stand-in vertical cliff |
| `flight.frame_switch_jump_px` | `macro-blade` path through the B4 to B5 hero-frame switch | worst on-screen jump of fixed world points <= 0.01 px (S0 measured 6e-4 px within one frame) | not measured |
| `flight.predict_err_rel` | `dive-orbit-to-valley` played with interactive predictor (not the exact path) | position error at +20 frames <= 1% of d | **0.23%** worst (d to the Twin Peaks summit, down to 0.68 m; worst in the final ease-out), p99 0.18%; 0.18% against height above the sphere (`examples/predict-err.rs`). `predict` 1.84 us per call, `update` 0.46 us (CPU only; GPU at P2 2,820 MHz busy with other agents, exclusive `gpu-lock` starved for an hour so the run was not locked) |
| `pass.flight_camera_cpu_ms` p99 | all golden paths | <= 0.05 ms | playback evaluate: 0.45 to 0.53 us per frame (release, mean over all frames, CPU only, load average 11 to 15; not a bench number) |

## Reference material for evaluation

- Larish, J. F., and Flach, J. M. (1990). Sources of optical information useful for perception of speed of rectilinear self-motion. *J. Exp. Psychol.: Human Perception and Performance* 16(2), 295-302. Basis for using v / d (eye heights per second).
- Eames, C. and R. (1977). *Powers of Ten* (film): the constant-log-rate zoom reference, one decade per 10 s.
- Fu, C.-W., and Hanson, A. J. (2007). A transparent interface to the multiscale universe (power-scaled coordinates), IEEE TVCG (research 02 section 7).
- Spike S0 (precision, near plane rule) and S1 (stress-case load), linked above.
- Real low-altitude flight footage at known speed and height (evaluation only), for a later perceptual check that 1000 mph at 100 m "reads" as that speed once motion blur exists (`camera-optics`).

## Open questions

1. **Owner decision needed on the speed model.** This spec recommends `v = k d` with a cap on `v / d`. It also states that both options in ARCHITECTURE.md section 11 question 1 are internally inconsistent: constant 1000 mph makes the dive 6 hours long, and a 1000 mph cap binds above 971 m. If accepted, update section 11 and the README line "fly toward North America at a thousand miles an hour" to describe a feeling, or tie it to the stress segment.
2. Is a 7.6 m/s ground-level limit acceptable for interactive play? Raising `R_max` is a bench question (generation headroom for grass and shrubs), not a camera question.
3. The nearest-surface query at B5 and B6 depends on a hero-object contract that does not exist yet (`core-coords`, `grass`, `micro-plant`). Until it does, the camera falls back to terrain distance, which is wrong below about 1 m in grass.
4. FOV default of 60 deg vertical (research 02 used it) gives 91.5 deg horizontal at 16:9, wide for a landscape photo. `camera-optics` may want a narrower default for photo-matched views; the bench must record FOV in every scorecard.
5. Who owns the sun position for bench paths: the path file (as above) or `celestial`'s defaults? Proposed: the path file names a UTC time, `celestial` computes the direction.
6. ~~The stress path's exit segment is inconsistent.~~ The GLO-30 bake (`flight-camera-0004`) uses S1's exit: 100 m to 2 m and 447 to 0.5 m/s log-linear over 3 s, with the reference terrain blending from the smoothed to the raw surface so the end is 2 m above the real ground (measured 2.02 m).
7. **`CameraState` name clash.** `stw-core-coords` also defines a `CameraState` (render camera: pos, rot, fov, viewport, near, cell). Proposed: this layer's type becomes `FlightState` with a `to_core(viewport, cell)` conversion, or core-coords renames its type to `RenderCamera`. Needs agreement before `render-core` consumes either.
8. **Band overlap widths** are not defined anywhere (ARCHITECTURE.md section 3 says only that bands overlap), so `band_blend` is always 0.
9. **Playback distance is unfiltered** (`d_eff = max(d_raw, 10 um)`): the filter needs history and playback must be a pure function of N. So near plane and v/d in playback follow terrain steps instantly. Fine for the bench; noted in case render-core sees near-plane popping.
10. Planet is a sphere (R = 6,371 km) by default behind the `PlanetShape` trait. `flight-camera-0004` added `Wgs84` (deterministic `dmath` port; agrees with `stw-planet-shape` to under 1 um, `tests/wgs84.rs`) and an optional top-level `planet = "sphere" | "wgs84"` in path files; existing files and pose hashes are unchanged. Real-terrain paths must use `wgs84`: on the sphere, GLO-30 heights land tens of km off.

## Log

- 2026-12-10: spec written (claude-agent-specs-b). Speed model recommendation and stress-path definition. M0 to M1.
- 2026-12-10: flight-camera-0002 and 0003 (claude-agent-camera). Crate `stw-flight-camera`: `CameraState`, `pose_hash`, `stw.path/1` parser and evaluator, speed model, `stw.input/1` scripted input, `stw-flight-path` tool (digest, csv, replay). Spec changes above (time knots, per-angle cubic, `velocity_break`, floor clamp). Determinism by construction: f64 math only through IEEE ops and the pure-Rust `libm` crate (platform libm differs in the last bits across glibc, musl, macOS, Windows). Local stand-ins until other layers land: `Ecef` and `near_plane` mirror core-coords; `Sphere` for planet-shape; flat and cliff surfaces for terrain. Visual: gallery/2026-12-10/110-flight-camera-speed-model.png. Maturity stays M1 (no engine to run in yet).
- 2026-12-10: flight-camera-0004 (claude-agent-coords3). Baked `stress-1000mph-100m` on Copernicus GLO-30: `bench/tools/bake_stress_path.py` (Python, deterministic: two bakes give identical bytes, sha256 `2a1f9419...56da`, 7.2 s on CPU, no GPU used) writes `bench/paths/stress-1000mph-100m-glo30.path.toml` (2,601 frames, content hash `7a6f0f88c7eb2a7b`, pose hash `47574899a7a9236b`) and the raw corridor to `$STW_DATA/derived/flight-camera/stress-1000mph-100m/`. Terrain along the track 1,295.7 to 1,336.9 m (inside the band, start unchanged). Spec change: speed = R_max x AGL over terrain low-passed with sigma 100 m (constant 447 m/s failed v/d by 2.5 to 4.6% on this DSM). Engine-side check `examples/stress-agl.rs` (independent geodesy and geoid): v/d error 1.06%, AGL 96.2 to 103.9 m. Added `Wgs84`, `planet` field in path files. Visual: gallery/2026-12-10/330-stress-path-glo30.png. The bench runner's `stress-1000mph-100m.path.toml` (sphere, stand-in) should point at this file.
- 2026-12-11: flight-camera-0005 (claude-agent-coords3). `predict.rs`: `CameraPrediction`, `PathPrediction` (exact: the path at N + n) and `LogRatePredictor` (constant log rate of d from the last two states, velocity scaling with d, last angular velocity held; exact for held input under `v = k d`, unit test). On the Dive fed frame by frame as if flown interactively, the pose 20 frames ahead is off by at most 0.23% of the true distance (target 1%); 1.84 us per `predict` call (target 10 us). Not yet consumed: `streaming` does not exist.
