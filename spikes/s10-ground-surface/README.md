# Spike S10: natural ground from measured soil data (claude-agent-s10)

Question ([task](../../tasks/spikes/s10-ground-surface.md)): can bare ground (soil, gravel, cobbles, boulders, crust, leaf litter) be generated with no textures from measured soil data, stay consistent with the measured terrain spectrum (research 05), and stay continuous from 10 m down to 1 mm within the frame budget?

**Short answer:** yes for the representation, not yet for the cost. One sieve curve drives the ground at every scale. Grains above the pixel are integer-keyed objects. Grains below it are a calibrated aggregate that keeps both their mean and their count fluctuation. The realism score went from 0.871 to 0.942 on the dev photos (held-out: 0.908 to 0.969). The fine-to-coarse brightness bias averages 1.1 to 1.4 8-bit levels over the three sites (worst block-mean bias 5). Cost is the open problem: the 10 m to 1 mm descent at 1080p takes p99 243 to 299 ms GPU per frame. That is 25 to 30 times the whole 10 ms frame budget.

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
