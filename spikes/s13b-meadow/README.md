# Spike S13b: meadow cost and handoff

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s13b-meadow-cost-and-handoff.md](../../tasks/spikes/s13b-meadow-cost-and-handoff.md). Starts from a copy of [S13](../s13-meadow/README.md) (design, LOD chain, reference tracer and real dimensions are described there and unchanged unless listed below). Every attempt is one line in [experiments.jsonl](experiments.jsonl) (s13b-001 to s13b-033).

**Question:** can S13's blade bands get under the 2.0 ms grass slice at 1080p, and can the E0 to E1 handoff get under the ADR 0010 gate (0.5 levels), by (1) compute rasterization or coverage splats of sub-pixel blades, (2) moving E1 closer, (3) a handoff designed against the gates?

## Results

**Measurement conditions.** RTX 4070 SUPER, exclusive `tools/gpu-lock` for every timing run, `nvidia-smi` sampled every 100 ms, only frames at P0 and at least 2,500 MHz kept. Quick mode: 300 frames along The Dive at 1920 x 1080, camera observer, sun a. Load average 3 to 70 during the day (other agents' builds); the desktop was in use (two sessions, four monitors). S13's bench warm-up (30 light frames at 10 km, about 0.3 s) left whole runs at 210 to 780 MHz under CPU load; the warm-up is now at least 4 s of 50 m frames and then continues until `nvidia-smi` reports 90% of the maximum clock (s13b-011). After that fix every run had 300 of 300 frames at full clock, except two runs whose clock fell mid-run (discarded, s13b-024).

### Cost, camera observer, 1080p, p99 ms per band (300 frames each)

| Configuration | 10 km to 2 km | 2 km to 300 m | 300 to 50 m | 50 to 5 m | 5 to 0.5 m | 0.5 to 0.1 m | Blades drawn (max) |
|---|---|---|---|---|---|---|---|
| S13 as shipped (`s0`, rerun) | 0.77 | 3.30 | 6.96 | 8.25 | 7.43 | 3.10 | 2.60 M |
| + exact speedups (`--opt 7`) | 0.78 | 2.64 | 5.26 | 6.52 | 6.00 | 2.68 | 2.60 M |
| + compute raster for bucket 0 (`--opt 71`) | 0.78 | 1.88 | 3.98 | 6.31 | 5.98 | 2.72 | 2.60 M |
| + blades 2 px wide (`--opt 71 --wmin 2`) | **0.76** | **1.50** | **2.88** | **4.83** | **4.93** | **2.56** | 1.30 M |
| blades 4 px wide (`--opt 71 --wmin 4`) | 0.77 | 1.53 | 2.13 | 3.49 | 3.89 | 2.32 | |
| 2 px and E1 at half the footprint (`--l0 0.06 --l1 0.125`) | 0.77 | 0.80 | 2.72 | 4.47 | 4.60 | 2.59 | |
| Phase split of `--opt 71 --wmin 2`: generation / shadow map / blade raster / E1 composite | 0 / 0.01 / 0.04 / 0.71 | 0.63 / 0.01 / 0.16 / 0.72 | 1.05 / 0.01 / 1.62 / 0.72 | 0.97 / 0.80 / 3.18 / 0.29 | 0.71 / 0.87 / 3.35 / 0.12 | 0.42 / 0.88 / 1.23 / 0.08 | |

Phase columns are each phase's own p99, so they do not add up to the total. Against the 2.0 ms slice: 10 km to 300 m now pass (0.76 and 1.50 ms); 300 to 50 m is 1.4x over; 50 m to 0.5 m is 2.4 to 2.5x over; 0.5 to 0.1 m is 1.3x over. Eye observer: see below.

What each switch is (all measured one at a time, s13b-001 to s13b-026):
- `--opt 1`: the raster reads each blade's density and bend from its record (packed into spare bytes) instead of re-evaluating the noise fields per fragment. Image identical within 0.02 levels.
- `--opt 2`: K(sun) per blade computed once in generation and stored in the record; with it, main pass -0.2 to -0.6 ms. Image identical.
- `--opt 4`: true blade area by 4-point Gauss-Legendre instead of a 32-segment strip sum in generation: generation -0.4 to -0.5 ms. Identical.
- `--opt 64`: blades at most 4 px long (bucket 0) drawn by a compute rasterizer after S1b (8-bit sub-pixel fixed point, 64-bit atomicMax visibility buffer, one sample per pixel, shaded once per pixel in a full-screen pass that writes depth into the MSAA pass). Blade raster 1.18 -> 0.20 ms (2 km to 300 m) and 3.59 -> 2.13 ms (300 to 50 m); generation +0.2 ms. Luminance +0.5% overall, +4% in the nearest rows of the 50 m view against MSAA (lavapipe 480 x 270).
- `--wmin 2`: thinning keeps blades at least 2 px wide instead of 1 (half the blades, each twice as wide, projected area preserved in expectation). E1/E0 in the blend band unchanged (0.952 vs 0.948, s13b-009).

Rejected (measured, no gain or a loss): per-slot frustum cull before building the blade (exact, no gain), vertex shading and two-colour Gauss shading of bucket 0 (biased +2% and +7.5% in the nearest rows), subgroup-aggregated emit (generation +0.1 to +0.2 ms), front-to-back ring order of cells (about 1%), 3-segment shadow casters (shadow pass unchanged at 0.88 ms: not vertex or triangle bound), 2048^2 shadow map (28 to 78% of pixels change by more than 2 levels), and the analytic coverage splat below (4 to 8x slower as written).

**Where the near bands' time goes** (50 m to 0.5 m, best configuration): blade raster 3.2 to 3.4 ms, of which a constant-colour fragment shader leaves 40 to 47% (s13b-006), so both rasterization of 0.8 to 1.3 M strips (buckets 1 and 2, 4 to 200 px long) and their shading matter; shadow map 0.8 to 0.9 ms whose cost is neither vertices, triangles, nor (by the quality test) resolution we can give up; generation 0.7 to 1.0 ms. Reaching 2.0 ms needs roughly 2.5x off all three together.

### Popping (S7 metric, lavapipe 480 x 270, 300 frames; pixels over 2 levels at p99, gate 2%)

| Configuration | 300 to 50 m | 50 to 5 m | 5 to 0.5 m |
|---|---|---|---|
| MSAA (S13, also `--opt 7`) | 11.7% | 14.9% | 16.8% |
| point-sampled compute raster (`--opt 71`) | 15.8% | 14.9% | 16.8% |
| analytic coverage splat (`--opt 581`) | **5.7%** | 13.7% | 16.5% |

Any continuous change of blade width flips samples in proportion to the total coverage change, whether spread over all blades or dithered per blade; only analytic (area) coverage turns a 0.5% width change into a 0.5% pixel change. The splat (s13b-022) does that for bucket 0: per blade, samples every half pixel carry the projected area 2 hw taper |dc/ds| ds |n.v| P^2 / (d^2 cos^3 theta) (the cos^3 is the pixel's solid angle off the view axis; without it the bottom rows lost 25% coverage), summed per (blade, pixel), opacity min(c, 0.995); a first pass accumulates per-pixel optical depth and two depth moments, the second weights each (blade, pixel) by its front-to-back transmittance (moment-based order-independent transparency). Luminance vs MSAA: mean 0.997, nearest row bands 0.975 to 0.986. It halves popping where bucket 0 dominates and does nothing for MSAA buckets 1 to 3, which carry the near bands. As written it costs 5 to 16 ms (s13b-026).

### Handoff E0 to E1

Engine-only step in the blend band (16 x 16 blocks, footprint 0.12 to 0.25 m; lavapipe 480 x 270, sun a, camera):

| | 50 m view | 5 m view |
|---|---|---|
| E1/E0 luminance, S13 (8 layers) | 0.952 (step -3.8 levels) | 0.903 (-6.4) |
| E1/E0 with 16 layers (`S13_NL=16`, tables re-measured) | 0.942 (-4.5) | 0.957 (-2.6) |
| Texture: block std of pixel luma, E0 / E1 | 24.8 / 0.7 levels | 28.8 / 2.9 levels |

- Ruled out as causes (s13b-009, -010): E0's thinning and widening (`--wmin` 0.5, 1, 2 give the same ratio), the hotspot, multiple scattering. Sun-only and sky-only are both dark in E1 at the grazing 5 m view (blend band at view zenith 87 to 88 deg, the edge of the K tables).
- Doubling E1's vertical layers halves the grazing step (5 m) and leaves 4 to 6% everywhere. S13's reference comparison put E0 2 to 5% bright and E1 2 to 4% dark; which side carries the residual at 1080p is what the references below measure.
- The texture step is 10 to 30x the mean step: E1 has no per-pixel variance. Moving E1 closer (item 2 of the task) makes this edge more visible, not less, until E1 carries texture.

### Against brute force at 1080p (GPU references)

Reference 960 x 540 (each reference pixel covers 2 x 2 engine pixels), sun a, camera, `--refmax` (pixels whose ground hit is farther are not traced). 50 m: 6 spp, refmax 400 m; 5 m: 6 spp, refmax 150 m; 0.5 m: 6 spp, refmax 30 m. Engine images of each configuration rendered against the same reference (`engcfg.sh`).

| View | Configuration | Meadow mean error | Block dE | Texture (engine / reference) | Blend band: E0 / ref, E1 / ref | E1 minus E0 (levels) |
|---|---|---|---|---|---|---|
| 50 m | S13 | -1.69% | 2.48 | 0.57 | 1.021, 0.915 | -7.4 |
| 50 m | `--opt 71 --wmin 2` | -0.77% | 2.82 | 0.73 | 1.061, 0.915 | -9.6 |
| 50 m | `--opt 71 --wmin 4` | -0.59% | 3.28 | 0.85 | 1.065, 0.915 | -9.8 |
| 50 m | S13 with 16 layers | | | | 1.020, 0.935 | -5.8 |
| 5 m | S13 | +0.16% | 2.17 | 0.72 | 1.036, 0.957 | -4.7 |
| 5 m | `--opt 71 --wmin 2` | +0.19% | 2.64 | 0.78 | 1.043, 0.957 | -5.0 |
| 5 m | `--opt 71 --wmin 4` | +0.59% | 4.64 | 0.98 | 1.043, 0.957 | -5.0 |
| 0.5 m | S13 | +2.76% | 2.70 | 0.80 | (no blend band inside 30 m) | |

The 0.5 m view with `--opt 71 --wmin 2` was not rendered against the reference (paused before that run).

- The handoff step at 1080p is larger than S13 measured at 480 x 270 (-7.4 levels at 50 m, against -3.9) because the blend band moves farther out and more grazing (view zenith 75 to 80 deg instead of 49 to 65) as the resolution rises. The residual is mostly E1: 8.5% dark against the reference in the blend band, while E0 is 2% bright. 16 layers take E1 to 6.5% dark.
- The compute rasterizer makes E0 4% brighter than MSAA in its region (one sample per pixel; also seen on lavapipe), which widens the step.
- Wider blades keep the mean (within 0.8% at 50 m) and the texture contrast rises toward the reference's (0.57 -> 0.85), at a higher block dE.

### E1 closer

`--l0 0.06 --l1 0.125` (blend band at half the footprint) with `--opt 71 --wmin 2`: 0.77 / 0.80 / 2.72 / 4.47 / 4.60 / 2.59 ms p99 (2 km to 300 m now 0.80 ms; the near bands gain only 0.3 ms because E1 replaces only their far part). Not shippable until E1 has per-pixel texture (the texture step above is already 25x at today's band).

### Eye observer (1080p at 1 arcmin per pixel, 300 frames, all at full clock)

| Configuration | 10 km to 2 km | 2 km to 300 m | 300 to 50 m | 50 to 5 m | 5 to 0.5 m | 0.5 to 0.1 m |
|---|---|---|---|---|---|---|
| S13 (`--eye`) | 1.16 | 11.19 | 15.70 | 11.18 | 6.35 | 3.47 |
| `--opt 71 --wmin 2 --eye` | 1.02 | 3.78 | 6.97 | 6.11 | 4.54 | 2.39 |

The eye draws blades 3.7x farther; the worst band improves 2.3x and is still 3.5x over 2.0 ms (blade raster 5.25 ms at 300 to 50 m).

## Tooling changes (all in this spike)

- Reference accumulation is resumable inside a pass (row cursor saved in the ladder json) and starts with 4-row dispatches that grow only while under 0.05 s (s13b-012, -018).
- `--refmax D`: the reference skips pixels whose ground hit is farther than D. Without it, rays near the horizon crossed kilometres of canopy and a single dispatch outlived the driver's context-switch timeout twice (kernel `NVRM: Xid 109 CTX SWITCH TIMEOUT`, 07:02 and 07:13), which hung the process with the shared lock held for 9 and 11 minutes. S13's GPU ladder was never run, so this had not shown up. A third hang at 07:40 with `--refmax 400` (secondary rays inside the canopy can also march up to 4,096 cells of 36-cell blade tests) led to two more guards: with `--refmax` each ray now stops after 512 cells (128 m), and `ladder.sh` runs each hold as `gpu-lock --shared timeout 260 ...` so a hang releases the lock after at most 260 s (s13b-031). Do not run `ladder` on the GPU without `--refmax`.
- Bench warm-up gated on the measured clock (above).
- `S13_NL=16` build switch for 16 canopy layers; `S13_NS4`, `S13_SMRES` experiment switches; shader compile errors are printed with their location.
- `cmp.py` (engine vs engine), `handoff.py` (blend-band step, texture, and vs reference), `abq.py` (per-band p99 table).

## Limits

- Nothing here is in the engine; `--opt` switches exist only in this spike.
- Accuracy and popping were measured on lavapipe at 480 x 270 except where 1080p is stated; the LOD chain at 480 x 270 ends E0 4x closer than at 1080p.
- The compute rasterizer is one sample per pixel: +4% in the nearest bucket-0 rows and more popping than MSAA.
- The splat's coverage is 8% above MSAA in the nearest rows (blades clump within a pixel; the per-pixel Boolean opacity assumes independence; a measured clumping index would fix it).

## Verdict

Against the task's acceptance criteria:

| Criterion | Result | Met |
|---|---|---|
| Each band at most 2.0 ms p99, 1080p | camera 0.76 / 1.50 / 2.88 / 4.83 / 4.93 / 2.56 ms (from 0.77 / 3.30 / 6.96 / 8.25 / 7.43 / 3.10); eye worst 6.97 (from 15.70) | 2 of 6 bands (camera), 1 of 6 (eye) |
| Handoff at most 0.5 levels | -4.7 to -7.4 levels at 1080p (E1 dark at grazing view; 16 layers: -5.8) | no |
| Popping under 2 levels in 98% of pixels | 11.7 to 16.8% over (MSAA); splat 5.7% where bucket 0 dominates | no |
| Luminance within 3% mean vs brute force at 1080p | whole meadow -1.7% to +0.6% at 50 m and 5 m for every configuration; blend band E1 -4 to -8.5% | yes (whole meadow), no (E1 at the band) |

What the measurements say the path is (not yet):
1. **Near bands (300 m to 0.1 m) need a different blade renderer, not tuning.** The exact speedups, the compute raster for sub-pixel blades and 2 px blades together took 17 to 59% off these bands; what remains is rasterizing and shading 0.8 to 1.3 M strips 4 to 200 px long (3.2 ms), a blade shadow map (0.85 ms) and generation (0.7 to 1.0 ms). Candidates: a visibility-buffer compute raster for buckets 1 and 2 (shading once per pixel), shadowing E0 from the canopy's own transmittance instead of a shadow map, persistent blade records updated incrementally instead of regenerated per frame.
2. **Popping needs analytic coverage for every sub-pixel blade.** Sample-based rasterization (MSAA or compute) cannot meet a 2% gate for blades that thin continuously. The splat proves the principle (5.7% vs 11.7%, mean within 0.3%); it needs one pass, tile-local accumulation and a clumping term to cost under 1 ms.
3. **The handoff is E1's problem.** E1 must (a) gain per-pixel texture from the ray-cast structure tables and (b) be fitted at grazing view against E0 renders (ADR 0010 point 9). Only then does moving E1 closer (2 km to 300 m: 1.50 -> 0.80 ms) become usable.

## Rerun

```sh
cd spikes/s13b-meadow
export CARGO_TARGET_DIR=/data/stw/cargo-target/meadow2
cargo build --release
S13_OUT=/data/stw/out/s13b ../../tools/gpu-lock --shared $CARGO_TARGET_DIR/release/s13b-meadow structure
R="--res 1920x1080"
../../tools/gpu-lock ./bench.sh quick s0 "$R" s7 "--opt 7 $R" s71 "--opt 71 $R" r71w2 "--opt 71 --wmin 2 $R"
python3 abq.py s0 s7 s71 r71w2
# references: always with --refmax, one shared hold of at most 200 s per call
./ladder.sh a cam 50 --res 1920x1080 --spp 16 --refmax 400
python3 handoff.py /data/stw/out/s13b/ladder a-cam-50
# lavapipe (no GPU lock): VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json S13_CAPDIV=8 S13_OUT=... <bin> still 50 --res 480x270 --opt N
```
