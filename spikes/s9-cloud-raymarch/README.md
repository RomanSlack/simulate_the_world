# Spike S9: one cloud ray marcher from orbit to inside a cumulus

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s9-cloud-raymarch.md](../../tasks/spikes/s9-cloud-raymarch.md) (the longer brief is [s9-cloud-flythrough-budget.md](../../tasks/spikes/s9-cloud-flythrough-budget.md)). Spec: [layers/clouds/README.md](../../layers/clouds/README.md).

**Question:** can a single band-limited density function and one footprint-limited ray marcher cover the whole Dive within budget: whole disc from 10,000 km, the limb from 400 km, the descent into a cumulus at the Dive rate, level flight inside cloud at 447 m/s and at 13.4 km/s, and the ground looking up? Budgets are 1.5 ms above 1 km altitude and 0.6 ms at or below 1 km. Does temporal reuse with the spec's non-reused near segment avoid visible flicker?

**Answer (short):**
- **Orbit and the limb are not the problem.** They were the spec's feared case. The whole disc and the limb cost **p99 0.19 ms**. Stepping by pixel footprint (4 to 64 steps) plus coverage-bound empty-space skipping makes the 700 km limb chord cheap. **No B0 2D impostor is needed for cost.**
- **Inside cloud at 447 m/s fails:** p99 **1.75 ms**, p50 1.51 ms, against 1.5 ms. The cost is the non-reused near segment: 24 steps, each with a 6-sample sun march (7 density evaluations per step), all spent before early termination. Fallbacks are measured below. **Cutting the sun march from 6 to 3 samples and the far segment from 64 to 32 steps brings every segment under budget:** in cloud p99 1.16 ms, ground 0.39 ms, with room left for the unbuilt shadow and sky passes. Its image-quality cost was not measured.
- **Ground looking up narrowly fails:** p99 **0.66 ms** against 0.6 ms (p50 0.52). The cost here is far-segment steps through the whole layer.
- **Every other segment passes:** descent at k = 0.46 /s p99 0.96 ms, in cloud at 13.4 km/s p99 1.18 ms.
- **Flicker from temporal reuse is not measurable.** Excess frame-to-frame luma change over a converged history-free reference averages 0.13 to 0.24 of 255 levels (p95 at most 1.0). Without reuse it is 0.7 to 3.6. The large frame-to-frame jumps at the 13.4 km/s cap (up to 23 levels) are in the converged reference too: crossing cloud fragments at 134 m per frame is real strobing, not a reuse artifact.
- **The spec's multiple-scattering model fails the slab test badly.** Wrenninge octaves are 85 to 94% too dark at tau 16 to 64 and transmit nothing through tau 64. No (a, b, c) with a <= b fixes it; neither does any setting with 3 or 8 octaves. The best is 5 of 32 cases within 10%. Fitting (a, b, c), the spec's plan, is not enough.
- **The coverage-preserving threshold is unbiased (bias at most 0.02), but per 0.25 deg cell it is off by MAE 0.15 to 0.26** with the spec's 3D coverage noise. It passes the spec target (MAE 0.012 to 0.030, max 0.086) once coverage noise is **2D per column and has no octave larger than the cell**.

## Rerun

```sh
cargo build --release
# timings (exclusive GPU lock; logs nvidia-smi every 100 ms; about 3 min of GPU time, plus queueing)
/home/roman/simulate_the_world/tools/gpu-lock ./bench.sh
# fallbacks, quick mode (every 4th frame of the path)
/home/roman/simulate_the_world/tools/gpu-lock ./bench.sh quick base-q "" light3-q "--light 3" light1-q "--light 1" \
    nnear12-q "--nnear 12" nfar32-q "--nfar 32" combo-q "--light 3 --nnear 12" \
    light3far32-q "--light 3 --nfar 32" quarter-q "--quarter"
# correctness and visuals (shared lock; timings not reported)
G="/home/roman/simulate_the_world/tools/gpu-lock --shared ./target/release/s9-cloud-raymarch"
$G flicker            # temporal vs 32-sample converged reference vs no reuse, C below 12 km, D, E, F
$G video              # stills for the contact sheet + flight.mp4 (every 2nd frame, 50 fps)
$G at 690,2300        # stills of any path frames (24 frames of warm history each)
./target/release/s9-cloud-raymarch slab       # CPU Monte Carlo slabs vs the lighting model, (a, b, c) fits
./target/release/s9-cloud-raymarch coverage   # cloud fraction per 0.25 deg cell (S9_COV_AMP, S9_COV_2D: CPU experiments)
python3 analyze.py base; python3 analyze.py base-q light3-q light1-q nnear12-q nfar32-q combo-q light3far32-q quarter-q
python3 make_gallery.py
```

Outputs go to `../../out/s9/`.

## What was built

- **Planet:** sphere, R = 6,371 km, flat-coloured ground at height 0 (stands in for the valley floor). No terrain.
- **Weather snapshot (synthetic stand-in, not ERA5):** a procedural 1440 x 720 (0.25 deg) RGBA8 map with cover, type (stratiform to cumuliform), base and thickness per column. It holds a global noise field, one Pacific front, a stratocumulus deck off California, and a cumulus field over 40.6 N 111.7 W (cover 0.40, base 2.4 km, 3 km thick). clouds-0004 replaces it with ERA5.
- **Noise:** generated on the CPU from integer hashes (pcg3d), tiling. Shape volume 128^3 RGBA8: gradient-noise fbm plus Worley at 4/8/16 cells. Detail volume 32^3 RGBA8. Sampled in ECEF. Each octave's camera offset is reduced mod its period on the CPU in f64, with camera-relative f32 offsets on the GPU. Each octave is rotated differently so lattices never align. Periods: coverage 240 km, 37 km, 7.3 km; erosion 2 km and 350 m.
- **Density (spec Decision 2):**
  - coverage-preserving threshold n > F^-1(1 - f), with the CDF tabulated per LOD state (3 tables);
  - cumulus or stratus height profile, then erosion;
  - sigma_t = 0.03 to 0.05 /m.
  - An octave is included when its wavelength exceeds 2x the pixel footprint, faded in over one octave. A dropped octave is replaced by its mean, so the mean density survives LOD.
- **Marcher:**
  - half resolution (960 x 540);
  - the ray is clipped to the 0.3 to 9 km shell and the ground;
  - steps are about one footprint long, geometric in distance, at least 4 and at most 64 (far) or 24 (near);
  - jitter is interleaved gradient noise with a golden-ratio offset per frame index;
  - empty-space skip: if the coverage upper bound (unfetched octaves at their maximum) is under the threshold, the sample costs 1 to 2 fetches;
  - the weather column is refetched every 2 km along the ray;
  - early termination at T < 0.01.
- **Lighting:**
  - 6 exponentially spaced sun samples (30 m to 960 m) when the footprint is under 1 km, 2 above;
  - Wrenninge octaves, N = 3. Renders use the slab-fitted unconstrained (0.8, 0.1, 0.4); the textbook (0.5, 0.5, 0.5) is far too dark, see Slab;
  - dual-lobe HG (0.8 / -0.3), standing in for the spec's HG plus Draine;
  - analytic sky and ground ambient;
  - energy-conserving step integration.
- **Temporal (spec scheme):**
  - D_near = clamp(50 v dt, 0, 5 km). The near segment is marched every frame and composited without history;
  - the far segment is accumulated (alpha 0.1), reprojected with the transmittance-weighted cloud depth, and clamped to the current 3x3 neighbourhood.
- **Atmosphere stand-in (the atmosphere layer is being built in parallel):**
  - a 256 x 128 transmittance LUT integrated on the CPU (Rayleigh plus aerosol, Bruneton/Hillaire constants, no ozone);
  - a 16-step single-scattering sky in the background pass (not counted as clouds);
  - a 6-step single-scattering aerial perspective at the cloud depth inside `clouds.reconstruct`. This is counted as clouds and overstates that pass compared with a froxel lookup.
- **Not built:** `clouds.shadow` (terrain shadow map), `clouds.sky` (sky view and SH9), bilateral upsampling (bilinear here), wind advection, sparse updating. The spec's provisional split gives shadow plus sky 0.15 ms. Measured passes should therefore fit **1.35 ms (above 1 km) and 0.45 ms (at or below)** to leave room for them.
- **Camera path (2,865 frames at 100 FPS):**

| Segment | What | Frames | v/d |
|---|---|---|---|
| A | dive 10,000 km to 400 km at k = 0.46 /s, nadir over the cumulus field | 700 | 0.46 |
| B | hover at 400 km, pitch from nadir up to the limb (limb dip 19.8 deg) | 400 | 0 (rotation) |
| C | dive 400 km to 3 km at k = 0.46 /s down the densest column (40.668 N, 111.660 W), pitch flattening below 30 km; crosses the cloud top at about 1.4 to 2.5 km/s | 1065 | 0.46 |
| D | level at 3 km inside the cumulus, 447 m/s, 3 s (D_near 224 m) | 300 | 0.15 |
| E | level at 3 km, 13.4 km/s (R_max at 3 km), 1 s (D_near 5 km) | 100 | 4.47 |
| F | valley floor, 1.7 m, pitch 30 deg, panning 200 to 260 deg toward the sun (35 deg elevation) | 300 | 0 (rotation) |

## Results

### Timing (RTX 4070 SUPER, 1920x1080 output, exclusive `tools/gpu-lock`)

2849 of 2865 frames at P0 and at least 2,500 MHz (median 2,835 MHz). An untimed adaptive 3 ms compute heater ran before each frame (S8's trick), and every frame was rendered 3 times; the median rep is kept. Load average 26 to 36 from unrelated work; desktop in use (2 sessions). "clouds" = `clouds.march` + `clouds.reconstruct` + `clouds.composite`.

| Segment | clouds p50 | p95 | p99 | max | march p99 | reconstruct p99 | composite p99 | budget | verdict |
|---|---|---|---|---|---|---|---|---|---|
| A orbit dive 10,000 to 400 km | 0.139 | 0.175 | 0.189 | 0.193 | 0.127 | 0.039 | 0.027 | 1.5 | pass |
| B limb at 400 km | 0.148 | 0.193 | 0.194 | 0.196 | 0.133 | 0.036 | 0.026 | 1.5 | pass |
| C descent k = 0.46 /s | 0.473 | 0.834 | 0.962 | 0.996 | 0.896 | 0.044 | 0.026 | 1.5 | pass |
| D in cloud, 447 m/s | 1.510 | 1.594 | **1.745** | 1.772 | 1.672 | 0.045 | 0.025 | 1.5 | **fail** |
| E in cloud, 13.4 km/s | 0.599 | 1.099 | 1.180 | 1.232 | 1.111 | 0.045 | 0.026 | 1.5 | pass |
| F ground looking up | 0.522 | 0.537 | **0.656** | 0.722 | 0.477 | 0.040 | 0.026 | 0.6 | **fail** |

The background pass (planet plus 16-step sky, not clouds) costs 0.17 to 0.24 ms p50.

Why the costs fall where they do:
- **Orbit and limb are cheap because the step count follows the footprint.** From 10,000 km a half-resolution pixel is 19 km, so a column takes 4 steps. At the limb, 64 long steps run over mostly empty coverage, at 1 to 2 fetches each. The worst point of segment A (10,000 to 400 km) is at 400 km, where the 37 km octave and more erosion fade in.
- **Inside cloud, every ray pays for its near segment.** That is 24 steps, each with 6 sun samples, before T < 0.01 ends the ray at 100 to 200 m. Nothing there is reused, by design.
- **At 13.4 km/s the near segment is 5 km long but still 24 steps,** so it is cheaper per metre. The frames are cheap once the camera has left the cloud (after about 0.45 s).
- **Looking up from the ground, every ray crosses the full 3 km layer.** Rays end early only under thick cloud.

### Fallbacks (quick mode, every 4th frame, exclusive lock)

Quick mode renders every 4th frame of the path (history off), so each segment has 25 to 267 frames. For D and F, p99 over 75 frames is the second-worst frame, so p95 is given too. Frames at full clock per run: 604 to 706 of 717. "Strict" is the budget minus the 0.15 ms the spec reserves for the unbuilt shadow and sky passes (1.35 / 0.45 ms). Chart: gallery `220-s9-chart-fallbacks.png`.

| Configuration | D in cloud 447 m/s p95 / p99 | F ground p95 / p99 | C descent p99 | E 13.4 km/s p99 | passes 1.5 / 0.6 | passes strict |
|---|---|---|---|---|---|---|
| base (6 sun samples, 24 near, 64 far steps, half res) | 1.69 / 1.75 | 0.68 / 0.73 | 0.98 | 1.10 | no | no |
| 3 sun samples | 1.21 / 1.22 | 0.47 / 0.51 | 0.76 | 1.04 | yes | no (F) |
| 1 sun sample (cost stand-in for a shadow-volume lookup) | 0.63 / 0.75 | 0.41 / 0.46 | 0.59 | 0.71 | yes | F marginal |
| 12 near steps | 1.25 / 1.32 | 0.67 / 0.74 | 0.69 | 0.77 | no (F) | no |
| 32 far steps | 1.56 / 1.57 | 0.39 / 0.42 | 0.86 | 1.22 | no (D) | no |
| 3 sun samples + 12 near steps | 0.70 / 0.94 | 0.64 / 0.75 | 0.77 | 0.85 | no (F outliers) | no |
| **3 sun samples + 32 far steps** | **1.13 / 1.16** | **0.35 / 0.39** | 0.75 | 0.73 | **yes** | **yes** |
| quarter-resolution march (480 x 270) | 0.45 / 0.45 | 0.19 / 0.19 | 0.29 | 0.32 | yes | yes |

- **The sun march is the main cost inside cloud,** and the far step count is the main cost looking up. Halving the near steps helps D less than halving the sun samples, because the near steps are only paid until early termination.
- **The 3 + 12 combination's F p99 comes from 2 to 3 outlier frames** whose march time was normal (march p99 0.42 ms). The p50 (0.46) and p95 are in line with "3 sun samples".
- **Quarter resolution is the cheapest by far** (all segments under 0.5 ms), but it halves cloud-edge resolution again. Its quality was not measured.
- **1-in-4 sparse updating** (the spec's other fallback) was not built.
- **None of these was checked for image quality.** Fewer sun samples shorten self-shadow reach from 1.9 km to 210 m (3 samples) and brighten cloud interiors. Fewer far steps coarsen distant clouds. The slab test above should be re-run for any chosen light-march change.

### Temporal quality (shared lock, correctness run)

The converged reference renders the same frame with no history: 32 jittered marches of the whole ray, 88 steps in one segment. "No reuse" is the spec scheme with history switched off. Measured on the 1080p tonemapped output as mean |luma difference| (0 to 255). This is a proxy, not FLIP, and a frame mean can hide a small flickering region.

| Segment | error vs converged p50 / p95: temporal | no reuse | frame-to-frame, converged (motion only) | excess flicker, temporal mean / p95 | excess flicker, no reuse mean / p95 |
|---|---|---|---|---|---|
| C below 12 km (cloud-top entry) | 1.73 / 6.02 | 2.21 / 6.46 | 1.31 | 0.13 / 0.81 | 1.41 / 2.80 |
| D in cloud, 447 m/s | 0.21 / 0.21 | 0.21 / 0.21 | 0.0007 | 0.001 / 0.001 | 0.001 / 0.001 |
| E 13.4 km/s | 2.11 / 3.93 | 2.44 / 4.11 | 3.33 (spikes to 23) | 0.24 / 1.00 | 0.75 / 1.65 |
| F ground looking up | 3.04 / 3.26 | 5.09 / 5.50 | 3.31 | -0.11 / -0.09 | 3.61 / 4.09 |

- **D is a uniform whiteout for all 3 s.** The cumulus is wider than the 1.34 km leg, and in-cloud visibility (about 100 m) is less than D_near (224 m). It tests the steady interior only. Entry is covered by C and repeated exits and entries by E.
- **The 6-level error in C is mostly a step-layout difference,** not reuse: the no-reuse frames show it too. The reference marches the whole ray as one 88-step segment; the spec splits it into 24 near plus 64 far. Temporal reuse is slightly closer to the reference than no reuse everywhere.
- **At the 13.4 km/s cap, the frame-to-frame change spikes to 23 levels in the reference itself.** Each 134 m frame jumps between cloud and clear air. The spec predicted this ("every frame a new whiteout"). It is real, not a reuse artifact, and reuse adds only 0.24 levels on average. Whether that strobing is acceptable to a viewer is a design question for `flight-camera` (spec open question 5): reuse does not make it worse.

### Slab accuracy (CPU, 200,000 photons per case)

- Setup: plane-parallel, conservative, HG g = 0.85, sigma 0.045 /m. BRF in a 10 deg cone at nadir and 60 deg, for reflection and diffuse transmission. The model uses the marcher's exact lighting (6-sample sun march, Wrenninge octaves), averaged over the same cone. The MC weights photons by 1/|mu| for a cone-averaged BRF.

| Configuration (a, b, c), octaves | mean abs error | max | cases within 10% |
|---|---|---|---|
| textbook (0.5, 0.5, 0.5), N 3, 6-sample sun march | 75% | 186% | 1 / 32 |
| textbook, exact sun optical depth | 75% | 165% | 0 / 32 |
| best fit with a <= b (energy conserving): (0.15, 0.15, 0.55) | 77% | 99% | 1 / 32 |
| best fit, a > b allowed: (0.8, 0.1, 0.4), used for the renders | 86% | 642% | 3 / 32 |
| best fit, 8 octaves: (0.6, 0.2, 0.55) | 85% | 621% | 5 / 32 |

- **Thick slabs:** the textbook octaves reflect 6 to 16% of the Monte Carlo value at tau 64 and transmit essentially nothing through tau 16 or more. MC: nadir BRF 0.94 and diffuse transmission 0.19 at tau 64.
- **Thin slabs:** they over-reflect at tau 1.
- **The light march is not the cause.** The 1.9 km sun-march cap barely matters (exact sun optical depth gives the same errors). The octave model itself cannot carry light through optically thick cloud.

### Coverage (CPU, 1 km columns aggregated to 0.25 deg cells)

Cells: 440 in the cumulus field (38 to 43 N, 114.5 to 109 W) and 800 over the Pacific (every 1 deg, 25 to 50 N). Errors are fraction minus the snapshot's cover.

| Coverage noise | mid-height fraction: bias / MAE / max | column "any cloud" after erosion: bias / MAE / max |
|---|---|---|
| spec: 3D, octaves 240 + 37 + 7.3 km (cumulus field) | +0.020 / 0.260 / 0.60 | +0.055 / 0.271 / 0.61 |
| spec (Pacific) | 0.000 / 0.154 / 0.67 | +0.009 / 0.155 / 0.67 |
| 3D, 7.3 km octave only (cumulus) | +0.002 / 0.020 / 0.066 | **+0.417** / 0.417 / 0.48 |
| **2D per column, 7.3 km octave only (cumulus)** | 0.000 / 0.019 / 0.060 | -0.027 / **0.030** / **0.086** |
| **2D per column, 7.3 km only (Pacific)** | 0.000 / 0.012 / 0.071 | -0.013 / **0.017** / 0.082 |

- **The threshold preserves cover only on average.** An octave longer than the 28 km cell decides each cell by whether one big blob is there.
- **The fix:** the snapshot is the large-scale field, so coverage noise should only add structure below the cell size.
- **3D coverage noise breaks column cloud fraction,** which is what ERA5 and MODIS report. Levels decorrelate with height, so "any cloud in the column" overshoots by +0.42. Sampling the coverage noise on the column (2D on the sphere, keeping shape and erosion in 3D) fixes both. The B0 vs B2 reflectance delta (`clouds.lod_reflectance_delta`) was not measured.

## Limits (read before trusting the numbers)

- **Not the engine.** Standalone compute passes with no terrain, no other layers, and no shadow or sky passes (0.15 ms reserved for those; see What was built).
- **Weather snapshot and atmosphere are stand-ins.** Cloud amounts, heights and colour are not validated. The renders use the unconstrained slab fit for brightness, which is not energy conserving.
- **D cost is for one cumulus at sigma up to 0.05 /m.** A denser cloud terminates rays sooner and is cheaper; a thinner, broken one is dearer per ray. E is the better proxy for broken cloud.
- **Flicker is a luma-mean proxy,** not FLIP; a region-level p99 was not computed.
- **Wind and time evolution are not built.** The field is frozen in time, so temporal reuse never faced moving cloud.
- **No determinism or CPU-vs-GPU density test was run** (the clouds-0005 task covers that). The noise texels are integer-hash generated, so they are bit-identical by construction.
- **The machine was heavily loaded:** load average 26 to 70 during the session. Timing frames were filtered to full clock, so the GPU numbers should hold.

## Verdict and recommendations

1. **Keep Decision 2 (one function, one marcher, all bands).** Orbit and limb cost under 0.2 ms, so the B0 2D impostor is not needed for cost. `clouds.lod_reflectance_delta` (not measured here) still decides whether it is needed for looks.
2. **Cut the in-cloud and look-up cost.** Adopt 3 sun samples and 32 far steps as the starting configuration (all segments pass, with the shadow and sky reserve left over), then check what it does to looks. A better long-term path: take the sun transmittance beyond the first 1 or 2 samples from a coarse sun-space optical-depth volume. That is the shadow-map idea from the spec's `clouds.shadow`, extended to the cloud's own self-shadowing; its cost is close to the "1 sun sample" row (D 0.75 ms) and it keeps long shadow reach. Quarter-resolution marching is the reserve if quality allows. The budget split (1.5 / 0.6 ms) itself can stay.
3. **Change the multiple-scattering model, not only its parameters.** Wrenninge octaves cannot reproduce thick clouds; fitting (a, b, c) (clouds-0008 as written) cannot reach the 10% target. Candidates, from the spec's own list: a precomputed multiple-scattering transfer table indexed by (sun optical depth, view optical depth, scattering angle), in the spirit of Hillaire 2020's atmosphere MS LUT, built offline against this Monte Carlo and later libRadtran; or a diffusion / two-stream term for the deep interior. Both cost about the same as the octave loop (1 to 2 fetches).
4. **Change the coverage noise.** Make it 2D per column, with octaves no larger than the snapshot cell. ERA5 already supplies everything larger. That passes `clouds.cover_vs_source` (MAE 0.017 to 0.030, max 0.086 against 0.03 / 0.10) and makes column cloud fraction match the source.
5. **Temporal reuse with the near-segment split: keep.** No measurable flicker at either speed. The strobing at the 13.4 km/s cap is in the content, and reuse adds almost nothing to it. Whether to cap camera speed near clouds (spec open question 5) is a comfort question, not a rendering one.
