# Spike S10: natural ground from measured soil data (claude-agent-s10)

Question ([task](../../tasks/spikes/s10-ground-surface.md)): can bare ground (soil, gravel, cobbles, boulders, crust, leaf litter) be generated with no textures from measured soil data, stay consistent with the measured terrain spectrum (research 05), and stay continuous from 10 m down to 1 mm within the frame budget?

**Short answer:** yes for the representation, not yet for the cost. One sieve curve drives the ground at every scale. Grains above the pixel are integer-keyed objects. Grains below it are a calibrated aggregate that keeps both their mean and their count fluctuation. The realism score went from 0.871 to 0.942 on the dev photos (held-out: 0.908 to 0.969). The fine-to-coarse brightness bias averages 1.1 to 1.4 8-bit levels over the three sites (worst block-mean bias 5). Cost is the open problem: the 10 m to 1 mm descent at 1080p takes p99 243 to 299 ms GPU per frame. That is 25 to 30 times the whole 10 ms frame budget. **S10b (below):** a per-frame relief bake brings the same descent to p99 3.1 to 6.7 ms (or 2.1 to 3.0 ms with a half-resolution bake) on an L40S at unchanged realism; not yet at the 1.5 ms target.

## How it works

1. **Measured inputs** (`py/fetch_soil.py`, cached under `/data/stw/raw/s10_soil/`, licences in its `manifest.json`):
   - SSURGO map unit and components (SoilWeb, public domain);
   - Official Series Descriptions (OSD) horizon colour, texture and structure;
   - SoilGrids 0 to 5 cm (coarse fragments, sand/silt/clay, SOC; CC BY 4.0);
   - Macrostrat bedrock lithology (CC BY 4.0).
   - Soil Data Access timed out or returned errors on every query; the failures are recorded in the manifest.
2. **Site recipes** (`py/derive_sites.py` -> `sites.json`; every number carries a `src` string):

   | Site | Location | Map unit | Fragments | Litter | Fine earth |
   |---|---|---|---|---|---|
   | talus | Broads Fork cirque under Twin Peaks (40.6050, -111.7215) | 508207 Rock outcrop 90% | Weibull d50 0.20 m, k 1.3 (talus field data), 95% cover, 4 Big Cottonwood Fm lithologies from Macrostrat | none | Starley 10YR 5/3 |
   | oak | Ferguson Canyon (40.6420, -111.7720) | 508180 Hades-Agassiz-Rock outcrop | Fuller n 0.5, D 0.25 m, cover = SoilGrids cfvo 21.8% | Gambel oak leaves 3 octaves (cover 0.62/0.45/0.30) and twigs | Hades 10YR 3/2 |
   | fan | Little Cottonwood mouth (40.5780, -111.7900) | 482911 Harkers, alluvial fan | Fuller n 0.45, D 0.6 m, cfvo 16.2% x 1.5, 60% quartz monzonite | sparse leaves, biological crust octave | Harkers 10YR 3/2 |

   - Sand runs as octaves 1.5 to 0.1 mm from the SoilGrids sand fraction. The subclass split is UNVERIFIED.
   - Crumb (aggregate) octaves come from the OSD structure grade and size.
   - Terrain noise octaves follow research 05's per-class RMS, extended one octave to 0.5 m.
3. **One height function** (`src/ground.wgsl`): H = T + max over octaves o of w_o h_o.
   - h_o are grains of b-axis size d_o, keyed by hash(seed, octave, cell, slot).
   - Occupancy per cell comes from the Boolean model, n = -ln(1 - f) / A.
   - w_o = smoothstep(2 px, 6 px, d_o) fades each octave in by its pixel footprint.
   - Rocks are faceted convex blocks (dome min planes), crumbs are domes, and Gambel oak leaves have 3 to 4 rounded lobes per side and cup.
   - The march takes slope-bounded steps with an early out on the finer octaves' maximum height, then 7 bisections.
   - Shadows are binary. AO uses 4 taps.
4. **The unresolved tail** (`composite()`), run from the finest octave to the coarsest:
   - `avg = K_view * mix(R, albedo_o, f_o)` and `R = mix(avg, point sample, w_o)`.
   - f_o (effective cover), albedo_o and K are **measured, not assumed**. The `calib` mode renders each octave alone with the same shader, at 16 px per grain, on flat ground: K_sun at 4 view elevations, K_sky, and a normals-only K_ndf. Results go to `out/s10/calib_<site>.json`.
5. **Variance-preserving tail:** each unresolved octave also adds its count fluctuation.
   - The covered fraction of a cell of side L has variance f(1 - f)A/L^2 (Boolean model).
   - It is drawn as a mean-1 lognormal gain, one draw per world cell, at the two power-of-two cell sizes just above the footprint, and blended continuously between them.

## The innovation and why

Most ground renderers have one source of detail per scale band:
- a texture or material for the far field;
- a displacement or scatter system for the mid band;
- decals or scans up close.

Each band is authored separately, so they disagree (S7's problem). Here **the measured particle-size distribution is the only source at every scale.**
- The same sieve curve gives the boulders you can see, the sub-pixel gravel's mean colour and shading, and that gravel's pixel-to-pixel speckle.
- The aggregate is **self-calibrated:** the coefficients come from rendering each octave with the production shader. Fitting an analytic BRDF (e.g. LEAN/LEADR) would describe a different surface from the one that is drawn.
- The aggregate **keeps the variance** as well as the mean. Prefiltering normally removes the variance; here it is put back with the Boolean-model statistic.

Compared against the alternatives with the same metrics:

| Tail representation | mean abs bias, 10 m to 3 cm (levels, 3 sites) | worst block bias | block p95 |
|---|---|---|---|
| 0 cut (geometry fades out, nothing replaces it) | 10.09 | 87.9 (oak, 10 m) | 24.4 |
| 1 mean albedo at nominal cover | 2.64 | 16.9 | 10.0 |
| 2 calibrated cover + normals-only K (LEAN/LEADR-like) | **1.07** | **4.1** | **7.6** |
| 3 calibrated cover + shadow and AO K (ours) | 1.39 | 5.1 | 8.0 |

How the bias was measured:
- 1 spp render vs a 4x4 jittered reference whose footprint (and so its LOD) is 4x finer, with the same exposure.
- Block means over 16x16 px blocks in 8-bit display levels (S7 method).
- Nine distances on the descent; the table averages the six from 10 m to 3 cm.
- Chart: `out/s10/chart_consistency.png` (gallery 240-s10-chart-consistency.png).

**What the measurements say:**
- Calibrated cover is what matters. Leaving the tail out entirely is up to 88 levels wrong at 10 m on oak litter, because the leaves vanish.
- The shadow/AO term (mode 3 vs 2) adds little under a 42 degree sun. The grain caps are low (max slope about 43 degrees, so at most a sliver of shadow; checked by brute-force ray casting).
- On the final build, mode 2 measures slightly better than mode 3 (mean bias 1.07 vs 1.39 levels). The shadow K over-darkens by 1 to 2 levels at 3 to 10 m. The descent and score views still use mode 3 (the default); the evidence says switch the default to mode 2, and treat the shadow K as unproven until it is tested at low sun.
- Grain geometry vs fBm: with the same colour calibration and no variance tail, fBm microrelief scores D 2.37 against 1.07 for the grains (table below). Discrete objects are what make ground read as ground.
- The bias that remains at 1 cm to 1 mm (up to 10 levels on oak, the same in every mode) is not the tail. It is shading aliasing of resolved leaf edges and veins at 1 spp.

| Realism alternative | mean D (dev) |
|---|---|
| fBm microrelief continuing the spectrum (no grains; `--flags 512`) | 2.369 (realism_score 0.448) |
| sieve-curve grains, mean-only tail (s07) | 1.160 |
| sieve-curve grains, variance-preserving tail (s13) | 1.070 |

## `ground/realism_score`

Defined in `py/score.py`.
- **References:** 33 licenced photos (CC0, PD, CC BY, CC BY-SA from Wikimedia Commons) in `bench/references/heldout/ground/{talus,oak_litter,gravel_fan}/`. They are gitignored and never read by the engine. The licence manifest is committed: `bench/references/ground-manifest.json` (23 dev, 10 held-out).
- **Statistics,** on a 512 px central crop of luminance:
  - radially averaged power spectrum slope at 8 to 128 cycles/image;
  - 101 quantiles of log(L / median);
  - colour (rg chromaticity, log mean/median);
  - a Portilla-Simoncelli-style Gabor texture summary (band energies, energy sparsity, cross-scale energy correlation).
- **D:** each term's distance is divided by the mean distance between photos of the class, and D is the mean of the 4 terms.
- **Score:** realism_score = mean over sites of min(1, D_c / D). D_c is the same distance measured for the class's real photos from the other split, so 1.0 means "as close to the photos as other photos of that ground are".
- **Caveats:**
  - The talus photos are European block fields; the only Gambel oak photo is in dev; the fan photos are mostly desert crust and pavement.
  - This scores "looks like natural ground of this class" more than "looks like the Wasatch".
  - It is a statistics metric, not a perceptual study.

## Results

### Realism climb

Every step is logged in `experiments.jsonl`. Chart: gallery 240-s10-chart-score.png.

| Step | Change | mean D dev | verdict |
|---|---|---|---|
| s00 | baseline | 1.193 | keep |
| s01 | humus/clay-coated sand | 1.234 | revert |
| s02 | weathered rock colour: saturation x0.5, value x0.8 | 1.168 | keep |
| s02b | saturation x0.3, value x0.7 | 1.161 | revert (inside noise) |
| s03 | per-clast value spread 0.7 | 1.164 | revert |
| s04 | clear-sky diffuse fraction 0.14 (Erbs 1982) | 1.189 | revert |
| s05, s06 | AO at 3 radii, stronger AO | 1.173, 1.195 | revert |
| s07 | Gambel oak leaf outline (3 to 4 rounded lobes per side), cupping | 1.160 | keep (override: metric neutral, botanically right, visibly better) |
| s08 | weaker granite speckle | 1.173 | revert |
| s09 | variance-preserving tail | 0.994 | keep |
| s10 | fix the level blend seam in s09 | 1.022 | keep (bug fix) |
| s11 | coated sand again, with the tail variance | 1.015 | revert (inside noise) |
| s12 | defaults baked, octaves recalibrated | 1.038 | keep |
| s13 | lognormal draw, top grain hides finer variance (consistency fixes) | 1.070 | keep |

- **Biggest lesson:** the renders lacked pixel-scale variance and a dark tail, not colour accuracy.
  - The photos' 5% quantile of log(L/median) is -2.6 to -2.8; the renders' was -0.9 to -1.7.
  - Their spectra were too steep (-2.2 to -2.5 vs -1.75 to -1.9).
- Darkening the lighting (s04 to s06) did not help: fewer than 5% of pixels are in shadow, so those changes only moved the mean. Putting back the sub-pixel grain fluctuation did help, by 0.15 in D.

### Spectrum vs research 05

`py/psd.py`, 4 stitched 1024^2 probe grids from 64 m to 32 um. Chart: gallery 240-s10-chart-psd.png.

| beta | 1-4 m | 4-32 m | 0.25-1 m | 1-25 cm | 1-10 mm |
|---|---|---|---|---|---|
| talus (measured steep/alpine: 3.96 +- 0.29, 4.06 to 4.17) | 3.79 | 4.34 | 3.09 | 4.08 | 3.88 |
| oak (measured foothill: 3.61, 4.17) | 3.98 | 4.18 | 5.20 | 3.25 | 2.82 |
| fan (measured fan: 3.09, 4.04) | 3.10 | 4.33 | 2.62 | 4.05 | 2.93 |

- Talus and fan match research 05 within its window-to-window spread at 1 to 4 m.
- Oak is 0.37 too steep at 1 to 4 m. It also has a spectral dip at 0.25 to 1 m (beta 5.2): the terrain noise stops at 0.5 m and the largest grains are sparse there.
- The step near 0.7 mm in the chart is a probe artefact: the 0.25 mm grid's own LOD fades grains below about 1.5 mm.

### Cost

Measurement setup:
- `bench.sh` under the exclusive `tools/gpu-lock` at 1920x1080, 600 frames per site.
- Descent from 10 m to 1 mm. Each frame is rendered 3 times; the max of the last 2 is reported.
- The 3 ms heater pass from S8 runs before each frame.
- nvidia-smi was sampled every 100 ms. 574 to 592 of 600 frames were at P0 and at least 2,500 MHz (median 2,715 to 2,730 MHz), and only those count.
- Desktop in use; load average 23 to 64 from other agents. RTX 4070 SUPER, driver 580.178.04. Analysis: `py/analyze.py base`, chart gallery 240-s10-chart-cost.png.

| Site | p50 ms | p99 ms | max ms | p50 at 10 m / 1 m / 10 cm / 1 cm / 1 mm |
|---|---|---|---|---|
| talus | 150.0 | 253.2 | 270.8 | 122 / 192 / 218 / 122 / 117 |
| oak | 199.9 | 299.3 | 338.6 | 125 / 210 / 267 / 198 / 167 |
| fan | 149.2 | 243.2 | 255.1 | 100 / 157 / 221 / 145 / 113 |

**Where the time goes:**
- Every pixel marches through up to 24 grain octaves. Each octave evaluates 4 cells x up to 4 slots.
- Then 4 extra height evaluations give the normal, 24 shadow steps follow, and AO takes 4 more taps. All of these run the full octave loop.
- Cost peaks at 10 cm to 1 m, where the most octaves are geometrically resolved at once.

**Path to budget ("not yet"):** about 30x is needed.
1. Normals from the analytic grain gradient instead of 4 extra evaluations (about 2x).
2. Shadow and AO only on the 2 or 3 coarsest resolved octaves, with finer ones taken from the calibrated K (the tables already exist, about 2 to 3x).
3. A per-tile max-height pyramid instead of the analytic bound, for fewer march steps (S8 proposed the same).
4. Half-resolution march with depth-aware upsampling (4x).
5. Cache the grains of each octave per tile for the whole frame instead of re-hashing per step.

None of these change the representation, but each needs its own measurement.

The 3 site runs held the exclusive lock for 16 minutes in one call. That breaks the 5-minute rule added on 2026-12-11; `bench.sh` now takes one lock per site.

### Determinism

- Repeat renders are byte-identical (5 of 5 descent poses per site).
- Grain ids on a 1024^2 probe are identical between runs.
- Grain identity (which grain, octave, slot) comes only from integer hashes. Positions and heights are f32 continuous values.
- Not done: a CPU port to compare GPU vs CPU keys (S8 did this).

## Limits (honest list)

- **Cost** (above) is far over any plausible ground slice.
- The variance tail is drawn per world cell, so it is temporally stable but blocky at 1 to 2 px. It also adds noise wherever the octave statistics say there is variance, including where a real camera's optics would blur it.
- Sand subclass split, crust cover, the fan surface-lag factor, leaf cover, rock colours and the lichen fraction are estimates. Each is marked UNVERIFIED or "estimate" in `sites.json`.
- Shadows are binary and come from one sun. There is no interreflection, no wetness and no subsurface in leaves.
- At a 42 degree sun the low crumb caps cast almost no shadow. Real aggregates are rounder and may need h_ratio about 0.5.
- The reference photos only partly match the sites (see caveats). A Wasatch photo set taken by us would be a better gate.
- The descent's fixed exposure is set at 10 m.
- Below the finest octave (0.1 mm sand) there is nothing. On a crust plate the 3 mm and 1 mm frames show a featureless surface with diagonal shading aliasing (contact sheets). Crust and rock micro-texture is the next octave to add.
- Granite speckle is drawn on a square 2.5 mm cell grid and looks like square pixels at 30 cm.

## Proposed layer split

- **`soil` (data):** the pipeline step that turns SSURGO/OSD/SoilGrids/Macrostrat into a per-cell `GroundRecipe`.
  - Contents: grain octaves {d, kind, cover, h_ratio, angularity, elongation, burial, albedo/lithology mix, mask}, the matrix Munsell colour, litter and crust, and calibration tables.
  - Baked at about 30 to 250 m, in the style of `sites.json`, with provenance per number.
- **`terrain-micro` (geometry):** H(p, footprint) and surface(p) (top grain id and local uv) from a recipe, with the footprint geomorph. It consumes terrain T from `terrain` and publishes height, normal and grain id to shading and to ecology (where plants can root).
- **`materials` (appearance):**
  - per-kind albedo and BRDF (lithology, speckle, lichen, leaf veins, crust);
  - the calibrated composite;
  - the variance tail.
  - The calibration (`calib`) runs offline per recipe class and ships as tables.
- Contract and ADR needed: the `GroundRecipe` schema and the octave-calibration table format.

## Rerun

```sh
cd spikes/s10-ground-surface
/data/stw/.venv/bin/python -I py/fetch_soil.py          # cached in /data/stw/raw/s10_soil, skips on rerun
/data/stw/.venv/bin/python -I py/derive_sites.py        # -> sites.json
CARGO_TARGET_DIR=/data/stw/spikes/s10/target cargo build --release
B=/data/stw/spikes/s10/target/release/s10-ground-surface
for s in talus oak fan; do ../../tools/gpu-lock --shared $B calib --site $s; done      # -> out/s10/calib_*.json
../../tools/gpu-lock --shared $B render --site fan --dist 3 --elev 50                    # one image
for s in talus oak fan; do for t in 0 1 2 3; do ../../tools/gpu-lock --shared $B consistency --site $s --tail $t --w 512 --h 288; done; done
/data/stw/.venv/bin/python -I py/fetch_refs.py ...      # reference photos (see its docstring)
/data/stw/.venv/bin/python -I py/climb.py TAG "hypothesis"   # views + score + experiments.jsonl line
/data/stw/.venv/bin/python -I py/score.py --tag TAG --split heldout
for sp in 0.0625 0.004 0.00025 0.000016; do ../../tools/gpu-lock --shared $B probe --site talus --n 1024 --spacing $sp --out ../../out/s10/psd/talus_grains_n1024_s$sp.f32; done
/data/stw/.venv/bin/python -I py/psd.py --site talus
./bench.sh [quick] TAG [--frames N] [--contact]           # timing: one exclusive gpu-lock per site, nvidia-smi log
/data/stw/.venv/bin/python -I py/analyze.py TAG; /data/stw/.venv/bin/python -I py/charts.py
for s in talus oak fan; do ../../tools/gpu-lock --shared $B determinism --site $s; done
```

Quick mode: `--quick` (fewer frames) on `descent`; `render --w 640 --h 360` for a look.

## S10b: speed (claude-agent-ground2, 2026-12-11)

Task: [spikes-s10b](../../tasks/spikes/s10b-ground-speed.md). Goal 1.5 ms p99 per 1080p frame. Realism must stay within 0.01 of held-out 0.969, and cross-scale agreement must be no worse than S10.

**Short answer:** p99 at 1080p on the L40S cloud GPU drops 18x to 37x (candidate A) or 39x to 62x (candidate B). Realism is unchanged. Agreement is mixed: worst bias and block p95 are the same or better, mean |bias| is 0.35 levels worse. Not yet at 1.5 ms:
- Candidate A: p99 3.1 to 6.7 ms.
- Candidate B (half-resolution bake): p99 2.1 to 3.0 ms, with somewhat worse agreement.

The change that did it is a per-frame relief bake with a max pyramid. Rays trace the bake instead of evaluating every grain octave at every step. The lead accepted the bake in principle.

### Method

- **Profiling mode** (`profile`, `./prof.sh`):
  - `shade()` is split into passes (march, surface + normal + composite, shadow, AO, final), each with GPU timestamps.
  - It runs at the 9 descent contact distances, median of 5 frames, with the 3 ms heater pass and a 3 s timed warm-up.
  - Clock, power and throttle reasons are logged every 100 ms; one exclusive lock per site.
  - Per-pixel counters: height() calls, octave evaluations, march steps, bake parallax and fallback fraction.
  - The split image is byte-identical to `main_img`, checked every run.
- **Every speed change is one `--opt` bit**, compiled in as a WGSL pipeline constant (`override OPTS`), so unused paths cost nothing. The bits are listed at the top of `src/ground.wgsl`.
- **Quality per step** (`py/speed_step.py`, run on the pod by `remote_quality.sh`):
  - realism on dev and held-out photos (the S10 score views);
  - image difference against the S10 renderer;
  - two tail-3 consistency measures at 512x288 over 9 distances. Summaries are mean |bias|, worst |bias| and mean block p95 over 10 m to 3 cm, as in S10.
- **The two consistency measures:**
  - **vs S10:** the reference is S10's own (S10 renderer, 4x4 spp, 4x finer LOD).
  - **self:** the reference is the same renderer and options at 4x resolution, averaged in linear light (`consistency --refres 4`). This measures whether the fast renderer agrees with itself across scales, which is what scale consistency asks.
  - On the S10 renderer the two agree: 1.39 / 5.13 / 8.02 vs 1.40 / 5.16 / 8.05.
- **Machines:**
  - Quality, the 1080p profiles and the descent bench ran on the rented L40S pod (`tools/remote`).
  - The 960x540 profiles of the first 14 steps ran on the reference RTX 4070 SUPER before the move to the cloud.
  - L40S numbers are not reference-machine numbers.

### Steps

Timing: 960x540 frame ms on the RTX 4070 SUPER, mean / max over the 9 distances. Quality: L40S.

| Step | change | talus | oak | fan | held-out | agreement self (mean / worst / p95) | verdict |
|---|---|---|---|---|---|---|---|
| p00 | S10 as is | 39.0 / 51.8 | 49.3 / 72.8 | 37.7 / 54.7 | 0.9686 | 1.40 / 5.16 / 8.05 | baseline |
| p01 | split passes (profiling) | 40.1 / 64.4 | 53.0 / 66.5 | 43.9 / 63.9 | identical image | = | keep |
| p02 | march with one height() call site, bisection early out | 34.4 / 51.4 | 46.4 / 64.1 | 28.9 / 41.2 | identical image | = | keep |
| p03 | quarter-res cone march start | 31.4 / 46.4 | 47.8 / 66.0 | 28.3 / 38.6 | 0.9685 | vs S10 1.39 / 5.11 / 8.05 | keep, superseded |
| p04 | height() exits once the point is known below the surface | 28.2 / 38.4 | 38.0 / 51.1 | 32.0 / 48.0 | 0.9685 | vs S10 1.39 / 5.11 / 8.05 | keep |
| p05 | normal from the top grain only (exact gradient of the max) | 26.7 / 36.7 | 32.7 / 47.0 | 32.3 / 48.7 | 0.9692 | 1.84 / 4.61 / 7.73 | replaced (p14) |
| p06 | shadow ray stops above the grain shell | 26.7 / 36.8 | 37.0 / 54.9 | 32.6 / 49.7 | 0.9692 | = p05 | keep |
| p07 | exact early exit in surface()/height() (top above every finer octave max) | 24.1 / 32.9 | 33.4 / 41.8 | 29.7 / 45.2 | 0.9692 | 1.84 / 4.61 / 7.73 | keep |
| p08 | **relief bake + max pyramid**; march, shadow, AO trace it | 2.12 / 3.10 | 5.77 / 26.3 | 2.10 / 3.50 | 0.9687 | vs S10 2.84 / 5.66 / 9.93 | keep |
| p09 | bake stores each texel's top grain; shading re-evaluates only it | 1.82 / 2.76 | 4.56 / 17.0 | 1.96 / 3.44 | 0.9704 | vs S10 3.32 / 7.66 / 10.8 | keep |
| p10 | analytic terrain gradient | 1.69 / 2.77 | 5.29 / 21.5 | 1.77 / 3.03 | 0.9703 | vs S10 3.31 / 7.66 / 10.8 | superseded |
| p11 | margin texels grow geometrically (q 1.025) | 1.55 / 1.79 | 2.70 / 7.68 | 1.69 / 1.85 | 0.9705 | 2.17 / 4.68 / 8.08 | keep |
| p12 | q 1.05 | 1.61 / 1.97 | | | 0.9708 | vs S10 3.35 / 7.68 / 10.9 | keep |
| p13 | bake at 2 px per texel | 1.03 / 1.22 | | | 0.9787 | 2.43 / 6.55 / 9.62 | B only |
| p14 | **normal by central differences of the baked H** (as S10's normal) | | | | 0.9695 | 1.75 / 4.76 / 7.61 | keep |
| p16 | **fused shading pass**, margin 512 px, q 1.05 (candidate A) | see below | | | 0.9702 | 1.76 / 4.74 / 7.75 | keep |
| p17 | as p16, bake 2 px per texel (candidate B) | see below | | | 0.9703 | 1.92 / 6.73 / 8.74 | lead decides |

Notes:
- The non-bake rows vary by about ±20% between batches (load average 5 to 77, clock dips between processes). p01 and p02 render byte-identical images, so their differences are noise plus the measured march gain.
- A first version of p04 also cut the exact evaluations (normals, AO, bake, confirm step) after one octave. It looked 3x faster in the surface and AO passes. It was a bug: fixed by applying the exit only to real ray heights, and re-measured.
- p05 made agreement worse: 1-spp pixels darker by 1 to 4 levels at 1 to 10 m. The exact gradient of the top grain is not the 2-pixel finite difference that S10's calibration tables were built with. p14 restores that finite difference from the bake at almost no cost.

### Result at 1080p (L40S, `./bench.sh`, 600-frame descent 10 m to 1 mm, exclusive pod lock per site)

| Site | S10 p50 / p99 / max | A p50 / p99 / max | B p50 / p99 / max |
|---|---|---|---|
| talus | 73.2 / 118.9 / 121.3 | 2.98 / 6.74 / 9.37 | 1.91 / 3.03 / 4.63 |
| oak | 97.2 / 140.3 / 143.1 | 3.37 / 4.02 / 4.07 | 2.08 / 2.28 / 2.35 |
| fan | 70.6 / 115.7 / 117.9 | 2.92 / 3.12 / 3.15 | 1.84 / 2.11 / 2.14 |

Measurement conditions:
- The A and B runs held 2,355 to 2,520 MHz on every frame (the L40S peaks at 2,520). The S10 runs sat at 2,265 to 2,310 MHz median under the power cap.
- `py/analyze.py` needs `TZ=UTC` for pod clock logs: the pod's nvidia-smi timestamps are UTC.
- Pod load average 8 to 26.

Configurations:
- **A:** `--opt 14334 --bake-q 1.05 --margin 512`.
- **B:** A plus `--bake-s 2`.

Where B's 1080p time goes (talus, max over distances): shade 1.05, march 0.48, bake 0.46, mip 0.06 ms.

Quality, A vs B:

| | A | B | S10 |
|---|---|---|---|
| realism held-out / dev | 0.9702 / 0.9394 | 0.9703 / 0.9476 | 0.9686 / 0.9424 |
| agreement, self (mean / worst / p95) | 1.76 / 4.74 / 7.75 | 1.92 / 6.73 / 8.74 | 1.40 / 5.16 / 8.05 |
| agreement, vs S10's reference | 2.10 / 6.81 / 9.78 | 2.62 / 7.60 / 11.3 | 1.39 / 5.13 / 8.02 |
| image difference to S10 (mean abs luma, px over 8 levels) | 5.2, 9.6% | 7.9, 15.6% | |

The comparison sheet (gallery 245) shows no visible difference at viewing size.

### What the bake is

Once per frame, the exact H (the full octave loop, LOD from the footprint) is evaluated on a grid of points of a reference plane through the camera target, parallel to the site slope. The grid points project to the pixel grid: one texel per s px. The margin is 512 px, and its texels grow by q = 1.05 per texel, so 256 margin texels at s = 2 reach far off-screen.

- **Storage:** relief r = H - plane, plus each texel's top grain (octave, id, centre).
- **Pyramid:** max over bilinear patches.
- **Tracing:** a ray's height above the plane is linear in t, and its texel trajectory is projective in t. So the march walks the pyramid with exact cell exits, then 4 sub-steps and a secant in the leaf patch. Shadow rays do the same.
- **Shading:** AO taps the bake. The normal is the 2-footprint central difference of the bake. Albedo re-evaluates only the top grain from the nearest texel.
- **Fallback:** rays that leave the bake fall back to the exact march from where the bake knew the ray was free.
- **Determinism:** all discrete decisions (grain ids, octaves) still come from the integer hashes. The bake is a camera-dependent cache of the same function.

### Limits and what is left (honest list)

- **Not at 1.5 ms on the L40S:**
  - B is 2.1 to 3.0 ms p99, A is 3.1 to 6.7.
  - Reference-machine (RTX 4070 SUPER) timing of A and B is still to do. The lead scheduled it later.
- **The largest pass is now shading (about 1 ms at 1080p).** It covers the composite over all octaves, the top-grain albedo, the bake shadow trace and the AO taps. Next levers:
  1. Sun visibility once per bake texel instead of per pixel.
  2. A per-frame table of the octave composite over log footprint (it depends only on the footprint and the top octave).
  3. Skipping the fBm-free terrain octaves already in the bake.
- **Talus spikes:** A reaches 9.4 ms at 2.1 cm, and B 4.6 ms at 5 mm. A few large-parallax rays still leave the bake there and take the exact fallback. A bigger margin or q only at those frames, or a bounded fallback, would fix it.
- **Agreement:**
  - Mean |bias| is 0.35 (A) to 0.5 (B) levels worse than S10.
  - The pattern is oak and fan 1-spp frames 3 to 5 levels darker at 1 to 3 m.
  - Worst and p95 are no worse for A.
  - Below 1 cm both measures move a lot for every config, S10 included: oak at 1 mm is -21 vs S10's reference, talus at 1 mm is +16 self.
- **The calibration tables were not re-fitted** for the bake path; `calib` still uses the S10 renderer.
- **Option bits that are dead in the final set:**
  - TERRAIN_GRAD (512) only feeds the top-grain normal, which the bake normal now overrides.
  - CONE (16) is skipped under the bake.
  - They stay as separate bits so every experiment can be reproduced.

### Rerun (S10b)

```sh
cd spikes/s10-ground-surface
S10_BIN=... ./prof.sh "TAG --opt N [--bake-q Q --bake-s S --margin PX]" ...   # per-pass profile, exclusive lock per site
python3 py/prof_table.py TAG ...                                                  # mean / max per site and top passes
../../tools/remote spikes/s10-ground-surface/remote_quality.sh COMMIT "TAG|hypothesis|--opt N ..."   # quality on the pod
../../tools/remote bash -c 'cd spikes/s10-ground-surface && S10_BIN=$CARGO_TARGET_DIR/release/s10-ground-surface ./bench.sh TAG --frames 600 --opt 14334 --bake-q 1.05 --margin 512'
TZ=UTC S10_FULL_MHZ=2300 python3 py/analyze.py TAG                               # pod clock logs are UTC
$B validate                                                                       # offline WGSL validation (naga)
```

## Sources

- Soil data: USDA NRCS SSURGO and OSD via UC Davis SoilWeb; ISRIC SoilGrids 2.0 (Poggio et al. 2021); Macrostrat (Peters et al. 2018).
- Munsell to reflectance: ASTM D1535 value function; Post et al. 2000 (SSSAJ 64), soil albedo = 0.069 V - 0.114.
- Talus clast sizes: Weibull fits to talus sieve data (d50 0.2 m, k 1.3), as cited in `sites.json`. Fuller curve (Fuller and Thompson 1907).
- Boolean model coverage: 1 - exp(-n A) (Matheron 1975; Chiu, Stoyan, Kendall and Mecke, *Stochastic Geometry*).
- Clast shape: Sneed and Folk 1958.
- Gambel oak leaves: Virginia Tech dendrology factsheet; litter depth and mass: Simonin 2000, FEIS.
- Diffuse fraction: Erbs, Klein and Duffie 1982.
- Prefiltered roughness: LEAN (Olano and Baker 2010), LEADR (Dupuy et al. 2013). Image statistics: van der Schaaf and van Hateren 1996; Portilla and Simoncelli 2000.
- Terrain spectrum: [docs/research/05](../../docs/research/05-wasatch-roughness-spectrum.md).
