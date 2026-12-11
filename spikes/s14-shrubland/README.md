# Spike S14: sagebrush steppe and Gambel oak scrub from 10 km to one leaf

Task: [tasks/spikes/s14-shrubland-all-scales.md](../../tasks/spikes/s14-shrubland-all-scales.md). Contract: [ADR 0010](../../docs/decisions/0010-appearance-prefiltering-contract.md) (Proposed), method: [research 07](../../docs/research/07-appearance-prefiltering.md) section 9.3. Sibling spikes: S12 (conifer forest), S13 (meadow); the structure here mirrors S12 (explicit levels, stochastic simplification, an aggregate crown, a stand material, brute-force references, exclusive-lock timing).

## Verdict

**Not yet, with a clear path.** The plants, the near levels and the far-field material work; the middle level and the cost do not.

- L0 (every leaf), the L0 to L1 morph and L1 match brute force: 0.3 m and 5 m views are within 0.3 8-bit levels on average (gate 0.5) for both species and both suns, and the sagebrush L1 tile BRF is within 1.4% mean / 3.8% worst (gate 3% / 8%).
- The L3 stand material, baked from brute-force tiles, passes the goniometer gate for sagebrush (1.2% mean, 5.4% worst) and narrowly fails for oak (4.1%, 14%, the 75 deg hotspot peak is smoothed by the phase-angle bins).
- **L2, the aggregate crown (turbid ellipsoid with fitted clumping), fails.** It has no hotspot (oak hotspot 71 to 96% low, sagebrush 7% low with a peak 1.6 to 4 times too wide) and is 40 to 60% too bright at 85 deg view in cross and forward scatter. In the 50 m view the L2 region is +11.9 levels (side sun) and +4.7 (hotspot); the L1 to L2 handoff step is +3.6 levels (gate 0.5).
- **Cost: 6 to 31 times over a 1 ms slice inside 300 m** with this software BVH tracer. Primary visibility alone (no shadow rays) p99 is 5.7 ms at 300 m, 20 ms at 50 m, 31 ms at 5 m and 11.5 ms at 0.3 m (1920 x 1080, 1 spp, full-clock frames). Only the far field is cheap (0.44 ms at 10 km, where only the L3 material is shaded).

The path: give L2 the hotspot and within-crown shading it lacks by deriving its phase function and extinction from shoot-level (fascicle) geometry rather than from single leaf normals (spherically averaged shoot STAR and shoot scattering, Smolander and Stenberg), or bake L2 per-crown BRDF/transmittance tables from L1 the way L3 is now baked from L0; e04 showed that skipping L2 is not an option (6x the cost at 300 m). The near-field cost belongs to the engine's rasterizer path (render-core), not to a compute tracer; this spike's timing is an upper bound on what software tracing of shrubs costs, not the engine's number.

## S14b (2026-12-11): L2 with a hotspot, L1 replaced from 20 m

Task: [tasks/spikes/s14b-shrub-l2-hotspot-and-cost.md](../../tasks/spikes/s14b-shrub-l2-hotspot-and-cost.md), branch `spikes/s14b-shrub`. Attempts s14b-e00 to e25 in `experiments.jsonl`. All GPU runs from e12 on were on the rented **NVIDIA L40S** (driver 595.112.07, pod load average 6 to 15), not the reference GPU; quick mode unless stated.

**Verdict: half way.** L2 now has the hotspot and is accurate enough to replace L1 from 20 to 30 m, which cuts the 50 m cost 3.1x and the L1 to L2 handoff step from +3.6 to under 0.5 levels. Side sun passes at 300 m. Hot sun still fails at 50 m and 300 m by 1.9 to 3.0 levels, the 300 m cost is 1.85x lower (not 2x), the oak hotspot is 12% high at sun 60, and the stand material L3 is now the weakest level (+2 levels at grazing side sun, -3.8 in hot sun).

### What changed (derived from L1 geometry, nothing hand-tuned)

1. **Kuusk (1985) bidirectional gap probability per crown.** A sun ray through an L2 ellipsoid gets exp(-sig_s L_s + sqrt(sig_s sig_v) x integral of c(k x) dx over the part of the sun chord shared with the view chord), k = |w_v - w_s|. c(delta), the correlation of gaps at separation delta, is measured on L1 crowns with parallel ray pairs (`src/corr.rs`, `s14 corr`): bisect c so the medium reproduces L1's P(ray 2 free | ray 1 free), then clean to monotone. This is the hotspot: at xi = 0 the sun ray retraces the free view path.
2. **Clump correction M(theta_s, theta_v, xi) per optical component** (leaf reflection, leaf transmission, wood). Visible L1 leaves sit in clumps that shade each other: the sunlit fraction of visible leaves falls from 0.99 at xi 0 to 0.24 at xi 125 deg (sagebrush), while the turbid medium stays near 0.7. M = L1 per-hit sunlit-visible scattering / medium (with the Kuusk own-crown term) on isolated crowns, 19 zeniths (5 deg) x 16 phase angles, from 4 crown variants (`s14 mtab quick`). Applied to single scattering and to the medium bounce. 15 deg zenith bins lost the hotspot in interpolation; 5 deg bins keep it.
3. **Bug fix: the ortho tile camera at grazing views** saw bare ground beyond the plant window (L3 bake and goniometer). Fixing it and rebaking L3 (`material-v2.bin`, 9 zenith bins incl. 89 deg) took the 300 m L3 region from +12 to +2.1 levels in side sun.
4. **Chain: L1 to L2 at 20 to 30 m** (was 90 to 140 m); L0 to L1 (6 to 14 m) and L2 to L3 (700 to 1100 m) unchanged.

Tried and reverted: bounce M for light from above only (e17), an 89 deg L3 bin alone (e15/16), L2 to L3 at 300 to 500 m (L2-L3 step +2.2, e21), and a phase-excess axis for the L3 table (e22: corners off the ts = tv diagonal still have no hotspot).

### Goniometer, L2 vs L1 (quick)

| | S14 L2 | S14b L2 | Gate |
|---|---|---|---|
| Sage R mean / worst | 15.2% / +62.6% | 2.8% / -13.3% (view 85) | 3% / 8% |
| Oak R mean / worst | 13.9% / -42.1% | 8.3% / -28.5% (back-lit forward scatter) | 3% / 8% |
| Hotspot R, sun 40 / 60 (task: within 10%) | sage -9 / -13%, oak -43 / -42% | sage -0.3 / -0.2%, oak -1.9 / **+11.9%** | 10% |
| Hotspot J (ADR 0010 porous: 10%) | sage -7 / -7%, oak -74 / -86% | sage +0.2 / +0.3%, oak -6.9 / **+10.4%** | 10% |
| Hotspot half-width vs L1 (ring 0 to 8 deg, coarse) | no peak | 15 to 27% narrower | 25% |
| Coverage C at view 85 (sage) | 0.717 vs 0.773 | 0.79 vs 0.86 | 0.01 or 5% |

L3 (stand material) vs L0, quick gonio with the full-mode bake: sage 4.1% mean, oak 5.1%, worst +23% at view 85 back-scatter; the oak hotspot peak at sun 40 is 19% low because table corners with ts != tv cannot reach xi = 0. **The oak L3 3% / 8% gate was not run in full mode** and would fail on the hotspot.

### Bands vs brute force (quick, L40S, mean 8-bit luma; gate 0.5)

| View | S14 chain (S14 medium) | S14b chain | Region detail (S14b) |
|---|---|---|---|
| 50 m side, sage / oak | +1.37 / +1.65 | **-0.97 / -0.83** | all L2; L2 -0.97 / -0.83 (was +11.4 / +10.9) |
| 50 m hot | +0.63 / +0.68 | **-1.86 / -1.96** | L2 -1.86 / -1.96 (was +4.6 / +4.0) |
| 300 m side | +4.53 / +4.56 | **+0.09 / +0.10** pass | L2 -0.33, L2-L3 hash +1.1 to +1.3, L3 +2.1 |
| 300 m hot | +0.60 / +0.62 | **-2.96 / -2.94** | L2 -2.4, hash -6.1, L3 -3.8 |

The S14 hot-sun numbers looked better only because two errors cancelled (L2 4 levels bright, L3 table contaminated by the ortho bug). Full-mode confirmation (half resolution, 32/128 spp) was not run for S14b; S14 found quick and full mode can differ by several levels in the L3 region (+4.1 vs +11.9), so the L3 numbers above are the least certain.

### Handoffs (quick, chain 20-30 / 700-1100)

| Handoff | Step side / hot, sage | oak | Resolved pop (ADR 0010 Amendment 1, gate 1e-4) | Noise floor |
|---|---|---|---|---|
| L0-L1 at 9 m | -1.07 / -0.36 | -1.02 / -0.37 | 2.1e-2 to 2.2e-2 | 0.24 to 0.42 |
| L1-L2 at 24 m | **-0.15 / -0.43** (S14 at 112 m: +3.64 / +2.42) | +0.15 / -0.15 | 5.9e-3 to 8.5e-3 | 0.24 to 0.34 |
| L2-L3 at 877 m | +1.64 / +0.49 (S14: +0.09 / -1.83) | +1.68 / +0.51 | 2.8e-2 to 3.5e-2 | 0.25 to 0.36 |

Resolved pop = fraction of pixels changing by more than 2 levels between consecutive frames of the 600-frame approach, each frame the mean of 8 fixed sample sets with the primary estimator (no shadow or bounce rays, `handoff` fields `pop_resolved_primary`). All handoffs fail 1e-4 by 60 to 350x: the hashed per-plant switch is a hard swap. The L2-L3 step got worse because L2 is now right and L3 is not.

### Cost (L40S, primary visibility p99, 1920 x 1080, ms)

Quick timing, 20 distances x 2 targets x 2 suns x 3 reps per chain, exclusive `gpu-lock`, 240 of 240 frames at full clock (2,520 MHz) in every run.

| Band | S14 chain | S14b, S14 switches | S14b, L1-L2 30-45 m | **S14b, L1-L2 20-30 m** | Ratio | ADR 0017 T (reference GPU) |
|---|---|---|---|---|---|---|
| 2 km | 0.79 | 0.84 | 0.83 | 0.83 | 0.95x | 0.75 |
| 300 m | 4.12 | 4.19 | 2.23 | **2.23** | **1.85x lower** | 2.75 |
| 50 m | 9.44 | 9.36 | 5.28 | **3.02** | **3.1x lower** | 2.75 |
| 5 m | 16.29 | 16.33 | 15.95 | 15.96 | 1.0x | 2.75 |
| 0.3 m | 6.48 | 6.47 | 6.46 | 6.45 | 1.0x | 2.75 (B5) |

Kuusk and M lookups cost nothing measurable (column 2). The 300 m view has no L1 left, so it only gets cheaper by moving L2 to L3 closer, which needs a better L3 (L2-L3 at 300 to 500 m: 1.17 ms but a +2.2 level step). **Against ADR 0017** (shrubs full-screen target T = 0.75 ms at 10 to 1 km, 2.75 ms below 1 km, reference RTX 4070 SUPER): the same S14 chain ran 1.4 to 2.3x slower on the reference GPU than on the L40S (300 m 5.72 vs 4.12, 50 m 20.07 vs 9.44, 2 km 1.83 vs 0.79), so the S14b chain is estimated at about 1.9 ms at 2 km (2.5x T), 3.1 ms at 300 m (1.1x), 6.4 ms at 50 m (2.3x, was 7x), 30 ms at 5 m (11x) and 11.5 ms at 0.3 m (4.2x). Estimates, not reference-GPU measurements. Inside 14 m the cost is L0/L1 BVH tracing, which ADR 0017 assigns to a raster path.

### Transfer to S12b (forest) and S13b (meadow)

- **Kuusk gap correlation with c measured from the explicit level** is generic: any aggregate (conifer crown volume, grass layer) where the next-finer level can be ray-cast. It needs only the per-crown chord geometry the volume march already has. S12b's light atlas is a visibility cache (now allowed with an error report, ADR 0010 Amendment 1); Kuusk is the cache-free alternative for the camera-sun correlation inside one crown.
- **Clump M tables** transfer where the aggregate is a turbid medium with a known leaf angle distribution: conifer shoots (STAR-like self-shading, the effect is larger than in sagebrush) and grass tufts. They are per species and per component and cost one trilinear lookup.
- **Not transferable as is:** M measured on isolated crowns fails in dense clones (oak back-lit forward scatter -29%); forest stands need M measured in the stand, or per height class.
- **The L3 table lesson transfers directly:** zenith x zenith x phase tables lose the hotspot at corners off the ts = tv diagonal unless the zenith bins are 5 deg or the axes are (mean zenith, zenith difference, phase excess).

## Results

RTX 4070 SUPER, driver 580.178.04, wgpu 31 Vulkan. Machine heavily loaded by other agents throughout (load average 30 to 56, four monitors, other GPU work between my lock holds). All runs 2026-12-11.

### Per-band error vs brute force (full mode)

Camera at 35 deg elevation looking at a sagebrush plant (oak target views are within 0.3 levels of these at 50 m and 300 m because both communities are in view; near bands below). Engine = the LOD chain; brute force = every plant at L0 out to 2.5 km. Both at 960 x 540 (half resolution), engine 32 spp, reference 128 spp. Numbers: 8-bit sRGB luma, mean over 16 x 16 full-resolution blocks of (engine - reference), mean absolute block difference, block contrast ratio engine/reference.

| Band | Side sun: mean, abs, contrast | Hotspot sun: mean, abs, contrast | Levels in view | Gate (ADR 0010) |
|---|---|---|---|---|
| 0.3 m sage | -0.08, 0.23, 1.002 | -0.05, 0.19, 1.004 | L0, morph | pass |
| 0.3 m oak (inside clone) | -0.20, 0.42, 1.000 | -0.12, 0.27, 1.002 | L0, morph, L1 | pass |
| 5 m sage | -0.31, 0.60, 1.010 | -0.01, 0.58, 1.006 | L0, morph, L1 | pass |
| 5 m oak | -0.18, 2.81, 1.006 | +0.04, 2.50, 1.015 | morph, L1 | pass (abs is sample noise in the dense clone) |
| 50 m | +1.55, 3.11, 0.932 | +0.69, 1.77, 1.037 | L1, L2 | fail: L2 region +11.9 / +4.7 |
| 300 m | +4.84, 4.94, 0.830 | +0.64, 2.16, 1.106 | L2, L3 | fail: L2 +3.5 / +1.1, L3 region +11.9 / -0.8 |
| 2 km, 10 km | no pixel-level brute force (the view spans about 13 km of ground; tens of millions of plants) | | L3 (2 km also L2 near the bottom edge) | goniometer stands in: L3 sage 1.2% / 5.4%, oak 4.1% / 14% |

The 300 m L3 region (pixels more than 1.1 km away, view zenith 81 to 90 deg) is +11.9 levels in side sun: the material table's highest view bin is 85 deg, so the last 5 deg toward the horizon are extrapolated. Quick mode (smaller bake tiles) gave +4.1 there; a bin at 88 to 89 deg is the fix.

### Per-level goniometer vs L0 (full mode)

Ortho tiles (sagebrush 48 m, oak clone 24 m wide, windows of 300 m and 220 m), 4 sun zeniths x 5 view zeniths x 3 azimuths plus a 13-point hotspot ring per sun, 96 x 96 px, 16 spp. R = BRF luma, relative to L0; C = view coverage; J = visible sunlit ground at the hotspot.

| Level | Sage R mean / worst | Oak R mean / worst | C max abs | Hotspot J | R gate 3% / 8% |
|---|---|---|---|---|---|
| L1 | 1.4% / +3.8% | 5.4% / +9.3% | 0.011 / 0.014 | sage -1 to -2%, oak -3 to -14% | sage pass, oak fail (L1 oak is 5% bright everywhere) |
| L2 | 10.5% / +54% | 14.8% / -43% | 0.042 / 0.030 | sage -7%, oak -71 to -96% | fail both |
| L3 (from L0) | 1.2% / -5.4% | 4.1% / -14% | (material) | peak smoothed | sage pass, oak fail |

### Handoffs and pops (full mode)

Step = mean block-luma change when every plant in the switch annulus moves from level l to l+1, measured at the geometric-mean switch distance. Pop = fraction of pixels changing by more than 2 levels between two consecutive frames of a 600-frame 10 km to 0.3 m approach with the same samples; the noise floor is the same frame with other samples.

| Handoff | Step side / hot (gate 0.5) | Pop fraction | Noise floor |
|---|---|---|---|
| L0 to L1 at 9.2 m | -1.11 / -0.41 (sage), -1.02 / -0.44 (oak) | 2.1 to 2.5% | 26 to 38% |
| L1 to L2 at 112 m | +3.64 / +2.42 | 0.6 to 0.9% | 24 to 31% |
| L2 to L3 at 877 m | +0.09 / -1.83 | 1.4 to 2.1% | 10 to 13% |

Pops are far below the per-frame sample noise everywhere: the hashed, rank-nested transitions do not flicker. The steps are the level errors themselves (L0 to L1 is the morph's -1 level loss in side sun; L1 to L2 is the L2 failure).

### GPU timing

Full run: 60 camera distances from 10 km to 0.3 m (log spaced), 2 targets x 2 suns x 3 estimators x 5 repetitions = 3,600 frames at 1920 x 1080, 1 sample per pixel, GPU timestamps around the shrub pass only. Exclusive `gpu-lock` in 48 holds of about 3.5 minutes, nvidia-smi sampled every 100 ms; 2,238 frames (62%) were at full clock (median 2,820 MHz) and only those are kept. Load average during the holds 7 to 29, desktop in use. Estimators: **primary** = first hit and its shading, no shadow rays (the part a rasterizer would replace); **direct** = plus one sun shadow ray; **path** = plus one bounce.

| Band | Primary p50 / p99 (ms) | Direct p50 / p99 | Path p50 / p99 | Full-clock frames |
|---|---|---|---|---|
| 10 km | 0.44 / 0.45 | 0.44 / 0.45 | 0.44 / 0.45 | 50 |
| 2 km | 0.83 / 1.83 | 3.10 / 7.26 | 3.09 / 10.07 | 50 |
| 300 m | 3.01 / 5.72 | 5.94 / 10.22 | 12.32 / 30.03 | 50 to 55 |
| 50 m | 12.71 / 20.07 | 22.69 / 37.15 | 58.01 / 91.60 | 165 to 199 |
| 5 m | 15.63 / 30.79 | 26.77 / 54.16 | 91.90 / 173.13 | 260 to 278 |
| 0.3 m | 5.67 / 11.54 | 9.40 / 21.21 | 86.01 / 118.82 | 150 |

Worst frames are at the oak clone margin at 4 to 6 m (primary 31.5 ms with 5,080 plants in the 2 m grid); the sagebrush target alone peaks at 17.6 ms primary p99 (50 m and 5 m). The shrub pass is 1 ms or less only beyond about 3 km, where everything in view is the L3 material. Chart: `gallery/2026-12-10/410-s14-timing.png`. Quick runs (20 distances) agreed within run-to-run noise of about 50% on this shared machine.

### Plants

| | Big sagebrush | Gambel oak |
|---|---|---|
| Variants | 16 (height 0.6 to 1.2 m) | 16 (4 height classes 1.5 to 5 m) |
| Stand | 3,608 plants/ha, crown cover 25.2%, LAI 1.17 | clones 3.6 to 9 m radius at 35% of 34 m cells; inside a clone 30,322 stems/ha, cover 97.7%, LAI 3.54 |
| Leaf projection G(mu) | 0.40 (vertical view) to 0.65 (horizontal): leaves ascend | 0.99 to 0.64: planophile |
| L0 / L1 primitives (all variants) | 858k / 219k for both species together, 1.93 M prims and 1.32 M BVH nodes on the GPU (135 MB) | |
| L2 fit | A_eff within 4% of L1 at every view zenith, clumping Omega 0.25 to 0.39 | small ramets +33% at nadir, -20% at the side |

## What was built

- `src/plants.rs`: deterministic plant library from procgen-core `seed4` (layer 41, placeholder): sagebrush with 4 to 7 stems from a short trunk, wedge leaves with three teeth in fascicles of 10 on 1.5 cm short shoots; oak ramets with lobed leaves on 3-order branching. Binned-SAH BVHs, leaf and wood optics tables, the L2 crown fit, and the chain L0, L0m (inflated bounds for the morph), L1, L2.
- `src/scene.rs`: ADR 0006 placement (shrub candidates at level 24, 0.54 m; oak clones at level 18, 34 m, with integer-hash existence, radius and height); sagebrush excluded within 0.8 m of clones; 2 m instance grid.
- `src/trace.wgsl`: compute path tracer: instance grid DDA, per-variant BVHs, leaf outlines evaluated analytically, ellipsoid crown media with per-cell chord clipping, L3 material lookup (8 sun x 8 view zeniths x 12 phase angles x 5 cover fractions, sun and sky parts), level selection by camera distance and per-plant hash rank (ADR 0010 transitions).
- `src/measure.rs`: L3 bake, goniometer, band views vs brute force, handoff steps and pops, GPU timing (timestamps, heat pass and a 0.5 s warm-up, nvidia-smi join).
- `queue.sh`, `run.sh`, `bench.sh`: every GPU job runs as a resumable queue drained in lock holds of about 3.5 minutes (shared for correctness, exclusive for timing).

## Rerun

```sh
cd spikes/s14-shrubland
CARGO_TARGET_DIR=/data/stw/cargo-target/s14 cargo build --release
BIN=/data/stw/cargo-target/s14/release/s14-shrubland
$BIN lib                       # builds and caches the library (CPU, about 3 min), prints stand statistics
./run.sh quick                 # bake, gonio, bands, handoff in shared holds: about 4 min of GPU
./run.sh                       # full mode: about 45 min wall time on the shared machine
./bench.sh quick q             # timing, 20 frames per approach, exclusive holds
./bench.sh full                # timing, 60 frames per approach
python3 analyze.py gonio bands handoff timing full    # tables and charts into out/s14/
python3 make_gallery.py approach; python3 make_gallery.py compare
$BIN still sage 5 side 9 16 0.5          # one view: target, distance, sun, level (9 = chain), spp, scale
```

S14b tables (CPU): `$BIN corr quick` (gap correlation c, `corr-c.json`) and `$BIN mtab quick` (clump correction, `mtab2-quick.bin`; without `quick` the full table, not yet built). `S14_L2=kuusk,m,mb` (default; `none` = the S14 medium), `S14_MTAB=quick`, `S14_EST=primary` (timing), `S14_MAXV=1` (single scattering). `./exp.sh NAME "line"...` runs a list into `out/s14b/NAME`; `python3 s14b.py gonio|bands DIR` summarizes. Chain experiments: `S14_LOD="d01a,d01b,d12a,d12b,d23a,d23b"` overrides the switch distances, `S14_OUT=dir` redirects outputs. Without a GPU, prefix `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json` and add `smoke` (lavapipe, about 100x slower). Every attempt is in `experiments.jsonl`.

## Limits

- L2 fails in S14 (above); S14b fixes side sun and the hotspot but not hot-sun brightness (see S14b). L3's oak hotspot is smoothed by the phase-angle bins (0, 0.5, 1, 2 deg near the peak), and view zenith above 85 deg is extrapolated.
- No brute-force pixel reference at 2 km and 10 km; the goniometer is the stand-in there.
- Optics partly UNVERIFIED (transmittances, wood, ground, autumn); the sagebrush hair layer is folded into a Lambertian leaf reflectance, so its sheen and extra backscatter are missing. Autumn oak is a leaf-optics swap only; the L3 table was not rebaked for it.
- Flat ground, a uniform sky, no wind, no seasonal leaf loss, no dead wood, no understory grass between the shrubs (S13's job), no eye-level observer study.
- Oak clone edges show regular rows of stems (one stem per 0.54 m placement cell); a dome-shaped clone profile was not modelled for lack of a source.
- Timing is a software BVH tracer, not the engine's renderer; CPU-side placement and scene upload are not timed. 62% of the full-run timing frames were at full clock on the shared machine; the rest were dropped, not corrected.

## Plant data (sources)

Gathered for this spike; VERIFIED means the number was read in the source text, UNVERIFIED means from a summary or my estimate.

| Quantity | Value used | Source |
|---|---|---|
| Big sagebrush height | 0.6 to 1.2 m (mountain big sagebrush, about 0.9 m average; Wyoming usually under 1 m) | Tilley, Ogle, St. John, Benson 2008, NRCS Plant Guide "Big sagebrush"; FEIS ARTTRIV, ARTTRIW (VERIFIED) |
| Crown diameter | 1.1 to 1.7 x height (0.7 to 2.0 m); measured 1.06 to 1.89 m | Ñaupari 2010, PhD dissertation, Univ. Idaho, p. 61 (VERIFIED) |
| Architecture | short trunk (mountain: thick) dividing near the ground into 4 to 7 ascending stems, crown even or flat-topped; persistent leaves in dense rosette-like clusters on short shoots, 2/5 spiral | Tilley et al. 2008 appendix 1; Welch 2005, RMRS-GTR-144, pp. 17-18 (VERIFIED) |
| Leaf | wedge-shaped, three tip lobes; mountain 1 to 2.5 cm long, about 3x longer than wide | Tilley et al. 2008; FEIS ARTTRIW (VERIFIED) |
| Hair layer | T-shaped hairs, a mat about 200 um thick over the whole leaf (the silvery look) | Welch 2005 p. 17 quoting Diettert 1938 (VERIFIED) |
| Canopy cover | mountain big sagebrush 15 to 40% (target 25%); Wyoming 6 to 20% at 90% of 107 intact sites, mean 12.3% | FEIS ARTTRIV; Davies, Bates, Miller 2006, Rangeland Ecol. Manage. 59:567 (VERIFIED) |
| Crown leaf area index | 2.5 (leaf area / crown projected area) | none found (UNVERIFIED estimate; Clark and Seyfried 2001 is the paper to check) |
| Gambel oak clump | diameter 7.2 to 18 m, 1.6 to 5.5 stems/m2 (mean 3.0), clumps 28 to 107 m apart, 9 of 10 clumps one genet | Chalmers, Mock, Kohl, Madsen, Nadkarni 2015, Forest Science 61 (VERIFIED) |
| Oak stem height | mean 2.3 to 4.0 m in stands; dense patches 0.9 to 6.1 m | Clary and Tiedemann 1986 and Harper et al. 1985, via FEIS QUEGAM (VERIFIED, secondary) |
| Oak leaf | about 13 cm (7 to 13), 3 to 4 deep rounded lobes per side, glossy above, paler below | USU Extension, Range Plants of Utah (VERIFIED) |
| Oak autumn | yellow to reddish brown; leaf fall in N Utah 2013: 97% left Sep 18, 57% Oct 18, 1% Oct 29 | USU Extension; Chalmers et al. 2015 table 2 (VERIFIED) |
| Oak stand LAI | 3.5 | none found (UNVERIFIED estimate) |
| Dome-shaped clone profile | not used | no source found |

## Optics (linear Rec.709, R G B)

| Element | Reflectance | Transmittance | Source |
|---|---|---|---|
| Sagebrush leaf | 0.243, 0.241, 0.173 | 0.06, 0.07, 0.03 | splib07a Sagebrush_IH91-1B band means (Kokaly et al. 2017, USGS DS 1035, VERIFIED); transmittance UNVERIFIED estimate |
| Gambel oak leaf, summer | 0.106, 0.158, 0.098 | 0.07, 0.12, 0.04 | splib07a Oak-Leaf-1 band means (VERIFIED); transmittance UNVERIFIED |
| Gambel oak leaf, autumn | 0.30, 0.17, 0.06 | 0.20, 0.10, 0.02 | UNVERIFIED estimate of "yellow to reddish brown" |
| Wood | 0.20, 0.17, 0.14 | | UNVERIFIED |
| Ground under sagebrush (soil, crust) | 0.24, 0.20, 0.16 | | UNVERIFIED |
| Ground under oak (litter) | 0.13, 0.10, 0.07 | | UNVERIFIED |

The sagebrush leaf is about twice as bright as the oak leaf in 400 to 700 nm and has red equal to green (the grey look); the oak leaf has green about 1.5x red. Ehleringer and Björkman 1978 (Encelia farinosa, UNVERIFIED) saw 400 to 700 nm absorptance fall from 81% to 29% as hairiness rose: pubescence is the dominant optical trait of sagebrush. It is modelled here only through the measured leaf reflectance (bi-Lambertian leaves); the hair layer's own angular scattering (sheen, extra backscatter) is not modelled (see Limits).
