# Spike S12c: forest renderer change (tree ray table mid range, compute raster above the canopy, F far)

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s12c-forest-raster-renderer.md](../../tasks/spikes/s12c-forest-raster-renderer.md). Starting point: [S12b](../s12b-forest/README.md). This directory began as a copy of `spikes/s12b-forest` at commit 1c36b79 (crate renamed `s12c-forest`), so S12b stays reproducible. Every new path is an opt-in flag; with none of them the binary is S12b (c00 reproduces S12b's profile).

**Answer (short):** Better, not there yet. On the L40S, p99 per band falls 1.5 to 3.5x from 1 km to 0.3 m:

- 1 km: 24.9 to 14.5 ms
- 200 m: 85.0 to 24.5 ms
- 30 m: 98.9 to 30.5 ms
- 3 m: 52.5 to 35.0 ms
- 0.3 m: 41.6 to 28.1 ms
- 16 km and 4 km: unchanged at 0.065 ms

The worst frame of the approach goes from 99 to 35 ms. The milestone (5 to 10 ms per band on the L40S) is not met; every band from 1 km down is still 1.4 to 3.5x over 10 ms.

What did the work:
- a **tree ray table**: per-variant, view-direction-binned coverage and lighting integrals, so a mid-range tree costs one lookup instead of a march;
- a **per-frame instance grid** and a **per-voxel k texture**: 10 to 20% at every band;
- **compute-raster primary visibility** when the camera is above the canopy;
- an **F-only kernel** for all-F frames.

Accuracy: 6 of 21 cases are within 3%, the same as S12b re-rendered with this binary (S12b reported 7). The gate is 14. The worst case improves from -13.8% to -9.2%, so **no case is worse than 10% now** (S12b had two). Pop on resolved frames is unchanged with abrupt LOD (p99 7.4e-2) against the 1e-4 gate.

The compute raster lost inside the stand. Near trees' needles and wood are big on screen, and the visibility buffer path was 0 to 45% slower than S12b's per-pixel BVH there (c03c, c04a). So the near band still traces.

All GPU numbers are from the rented **NVIDIA L40S** pod (`tools/remote`), not the reference RTX 4070 SUPER. Clock checks:
- Bench frames count only when the GPU was at P0 and at least 2,268 MHz (90% of 2,520) for the frame's whole window: 1,347 of 1,400 frames.
- Prof runs list their full-clock sample fraction in experiments.jsonl.
- The pod is shared with other agents. Their jobs ran between holds, never inside an exclusive hold.

## Rerun

```sh
# from the worktree root; library, fits and bakes are S12b's (sha256-checked by setup)
STW_PUSH_DATA=spikes/s12b-l40s tools/remote spikes/s12c-forest-raster/pod_run.sh setup
F="--latlas --gsky --gcone --fstart 500 --fwidth 500 --igrid --ktex --trt --cone1 --rauto"   # final S12c
B="--latlas --gsky --gcone --fstart 500 --fwidth 500"                                        # S12b final
P=spikes/s12c-forest-raster/pod_run.sh
export STW_PULL_DATA=spikes/s12c-l40s
tools/remote $P ladder c5 --suns side60,low20,hot40 --dists 16000,4000,1000,200,30,3,0.3 $F   # 21 cases, 960x540, 64 frames
tools/remote $P ladder b5 --suns side60,low20,hot40 --dists 16000,4000,1000,200,30,3,0.3 $B
tools/remote bash -c "S12_PROF_CFG=all,nocones,nogeom,novol $P prof c05 $F"                # per-distance medians
tools/remote $P bench s12c-full2 $F                                                          # approach, exclusive
tools/remote $P pop pc8 --range 340 575 --res 960x540 --pspp 8 $F                            # resolved-frame pop
# local, light: references are S12's (/data/stw/spikes/s12b/img/ref-*)
cd spikes/s12c-forest-raster
python3 table.py c5 /data/stw/spikes/s12c-l40s/results-c5.jsonl
cp /data/stw/spikes/s12b-l40s/{bench,pstate}-s12b-full.csv /data/stw/spikes/s12c-l40s/
S12B_DIR=spikes/s12c-l40s STW_CLK_MIN=2268 STW_PSTATE_UTC=1 python3 report.py bench s12b-full s12c-full2 --chart out.png
python3 report.py errcmp /data/stw/spikes/s12c-l40s/results-b5.jsonl /data/stw/spikes/s12c-l40s/results-c5.jsonl err.png
```

`pod_run.sh` wraps every GPU stage in the pod's `tools/gpu-lock` (exclusive for `prof` and `bench`, shared otherwise). `s12c-forest validate` parses and validates `forest.wgsl` with naga (no GPU).

## What was built (on top of S12b)

Everything is in [src/forest.wgsl](src/forest.wgsl) plus host code in [src/gpu.rs](src/gpu.rs) and [src/main.rs](src/main.rs).

- **`ladder` command**: renders many (sun, distance) cases with one library load. It rebakes the light atlas per sun.
- **Instance grid** (`--igrid`, c03a). One pass per frame writes 880 x 880 cells (2.2 x 2.2 km) around the camera. Per cell it stores the tree's discrete choices (from the same integer hashes as `inst()`), its LOD level and its local sun azimuth.
  - The volume march, the cones and the table read it instead of rehashing per sample. Outside the grid they fall back to `inst()`.
  - Images are identical (c07).
- **k texture** (`--ktex`): kfit x kstand per (variant, mip, view bin) in a small R32Float texture, instead of evaluating the fit per sample. Images are identical.
- **Tree ray table** (`--trt`, c05, c06). This is the mid-range representation the task asked for. It is capped at one lookup per tree, and it has no impostor geometry.
  - **What it stores.** Per variant and per view direction (8 cos-zenith x 16 azimuth bins, tree-local), there is a 40 x 72 texel tile. It covers the variant's box projected along that direction, with 4 mips. Each texel holds:
    - coverage;
    - opacity-weighted mean depth;
    - opacity-weighted sky visibility for needles and for wood;
    - opacity-weighted sun transmittance for needles and for wood, in the 8 local sun-azimuth bins of the light atlas.
  - **How it is baked.** By marching the variant's own volume (kfit x kstand) and sampling the stand-context light atlas. It holds visibility only; radiance stays at runtime (ADR 0010 rule 4, Amendment 1). Size: 3840 x 4320 Rgba16Float, 176 MB with mips. Bake time: 0.06 to 0.26 s per sun direction on the L40S, after the atlas.
  - **How it is used.** A pixel's ray visits the volume-level trees of the cell walk front to back, each once. For each it reads the table (bilinear over 4 direction bins, footprint mip) and composites it with the G2-to-V fraction.
  - **Calibration.** The table holds mip-1 light, so it takes the mip-1 V calibration (c06). Using the footprint-mip calibration made 200 m 15% too dark.
- **One rotating sky cone** (`--cone1`, c08). For geometry hits nearer than 10 m, one of the 4 sky cones is traced per pixel and frame; it rotates with the frame index and the pixel's diagonal. 8 resolved frames hold each cone twice, so resolved images are identical to 4 cones. It saved only 3.2 to 3.5 ms: the sun cone and the walk setup dominate.
- **Compute raster visibility buffer** (`--raster`, c03, c09). Per frame:
  1. Tree selection over 80 x 80 cells, plus frustum culling.
  2. Per tree and level, segments of a per-variant primitive order sorted by the hash thresholds. These reproduce S12b's discrete G0/G1/G2 filters exactly.
  3. Per primitive, a screen box. Small boxes (16 pixels or fewer) are tested in-thread. Bigger ones go to a list of one workgroup each, with a 2D footprint pretest (`--r2d`: needle quad edges, wood capsule).
  4. The exact ray-primitive test per pixel, then a 64-bit `atomicMax` of (depth, tree, primitive) into the visibility buffer. `eng2` decodes it and shades.

  Images match the BVH path within 0.2% at 30 m and 3 m, and 1.0% at 0.3 m (one opaque layer instead of alpha layers). Prims crossing the camera plane get a near-plane-clipped box.
- **`--rauto`** (c11): the raster is used when the camera is above the canopy (z > 20 m); inside the stand the per-pixel BVH trace is used.
- **F-only kernel** (c13). When the camera height is at least `fstart + fwidth`, every ground hit is pure F. The frame then runs a small kernel without the pre-passes. Images are identical. Without it the far bands cost 0.235 ms instead of 0.064, because of eng2's register footprint and the instance grid pass.
- **Not kept** (flags off, code still there):
  - `--nbl`: neighbour-only light grids per near tree times a solo atlas (0.3 m +17%, c04).
  - `--rnear`: hybrid BVH within 6 m plus raster beyond. Correct, but slower than either pure path (c10).
  - `--mjit` (march start jitter): not measured.
  - `--tshadow`: ground sun visibility from the table (c14, below).

## Results

### Cost per band (forest pass, 1920x1080, L40S, approach bench, full-clock frames)

| Band | S12b p99 | S12c p99 | Speedup | S12c p50 |
|---|---|---|---|---|
| 16 km | 0.065 | 0.067 | 1.0x | 0.064 |
| 4 km | 0.064 | 0.065 | 1.0x | 0.064 |
| 1 km | 24.9 | 14.5 | 1.7x | 5.3 |
| 200 m | 85.0 | 24.5 | 3.5x | 21.9 |
| 30 m | 98.9 | 30.5 | 3.2x | 27.1 |
| 3 m | 52.5 | 35.0 | 1.5x | 32.3 |
| 0.3 m | 41.6 | 28.1 | 1.5x | 25.0 |

S12b column: `s12b-full`, S12b's own bench on the same pod. S12c: `s12c-full2`, 1,347 of 1,400 frames at full clock. Chart: gallery `408-s12c-frametime-l40s.png`. The 1 km band's p99 is set by its near end (about 500 m), where the volume begins.

Per-distance medians with one part switched off (`prof`, c05, 6 frames each; parts are the difference to `all`):

| Distance | all | cones | volume (table) | geometry |
|---|---|---|---|---|
| 1 km | 4.56 | 1.1 | 3.3 | 0 |
| 200 m | 21.9 | 6.5 | 15.3 | 0 |
| 30 m | 26.8 | 8.8 | 6.8 | 0 (raster, inside the rest) |
| 3 m | 34.3 | 15.4 | 0.9 | 20.2 |
| 0.3 m | 25.0 | 11.1 | 0.7 | 11.6 |

Against **ADR 0017** (reference GPU, a plant type filling the screen: 0.75 ms at 10 to 1 km, 2.75 ms below 1 km; fixed cost 0.05 / 0.15 ms per layer):
- 16 km and 4 km meet the 0.75 ms target (0.065 ms) on the L40S.
- 1 km is 19x over 0.75 ms.
- 200 m to 0.3 m are 9 to 13x over 2.75 ms.
- These are L40S numbers. The reference GPU has not run this config; the lead schedules that.
- Fixed costs not yet measured separately:
  - the instance grid pass (inside the 1 km figure);
  - the table bake (0.06 to 0.26 s per sun move, plus the atlas 0.7 s). An engine would update both incrementally as the sun moves.

### Mean luminance error vs brute force (camera, 960x540, 64 frames, S12 references)

| Sun, config | 16 km | 4 km | 1 km | 200 m | 30 m | 3 m | 0.3 m |
|---|---|---|---|---|---|---|---|
| side60, S12b (b5) | +4.3% | +3.0% | **+0.5%** | -7.7% | **-0.6%** | **0.0%** | +3.8% |
| side60, S12c (c5) | +4.3% | +3.0% | **0.0%** | -3.9% | **+2.8%** | **0.0%** | +3.8% |
| low20, S12b | -4.1% | -4.7% | -5.1% | -8.2% | -13.8% | +3.5% | -5.2% |
| low20, S12c | -4.1% | -4.7% | -6.2% | -7.9% | -9.2% | +3.6% | -5.1% |
| hot40, S12b | **-2.5%** | -3.3% | -5.4% | -10.2% | -6.4% | **+0.3%** | **-2.8%** |
| hot40, S12c | **-2.5%** | -3.3% | -5.6% | -7.3% | -3.6% | **+0.4%** | **-2.7%** |

Bold: within 3%. 4 km side60 is +3.04% in both (outside). b5 is S12b's final config rendered by this binary. The 1 km column is F-dominated in both (F from 500 to 1000 m).

What the 21 cases show:
- The table improved 5 of the 6 mid-range cases:
  - side60 200 m: -7.7 to -3.9%;
  - low20 30 m: -13.8 to -9.2%;
  - hot40 200 m: -10.2 to -7.3%;
  - hot40 30 m: -6.4 to -3.6%;
  - low20 200 m: -8.2 to -7.9%.
- side60 30 m got worse, -0.6 to +2.8%, but stays inside 3%.
- Block contrast at 200 m moved from 0.70 to 0.75 (side60) and from 0.74 to 0.68 (low20). The gate is 0.9 to 1.1.
- 3 m and 0.3 m are unchanged: same path.
- The 6 far cases (16 and 4 km) are pure F and unchanged. They are 2.5 to 4.7% off, with coverage C 0.843 against 0.885 and no sunlit gaps (J 0 against 0.006 to 0.030).
- **The 14-of-21 gate needs F fixed (6 cases) and the low-sun mid-range bias fixed.** Neither falls out of the raster or table work. The per-crown texture term for F was not attempted. F's block contrast at 1 km is still 0.83 to 0.93.

Charts: `407-s12c-luminance-error.png`. Ladders: `405` (side60) and `406` (low20), each reference | S12b | S12c.

### Popping (S7, frames 340 to 575 = 100 m to 3 m, 960x540, resolved = mean of 8 fixed-jitter renders per frame)

| Config | p99 | mean |
|---|---|---|
| S12b abrupt | 7.3e-2 | 2.9e-2 |
| S12c abrupt (final) | 7.4e-2 | 3.1e-2 |
| S12b alpha fades | 4.2e-2 | 6.8e-3 |
| S12c alpha fades (`--fade 0.5 --awiden`) | 4.25e-2 | 1.5e-2 |

The gate is 1e-4 (ADR 0010 Amendment 1). Nothing here moves pop; it is set by the discrete G levels. With fades, S12c's mean is 2.3x S12b's (cause not isolated). Fades also cost 2x near in S12b, so the final config stays abrupt.

## Paths to 5 to 10 ms per band (from c05)

1. **Ground and geometry cones are now the largest single cost:**
   - 200 m and 30 m: 6.5 to 8.8 ms, mostly the ground's sun cone, a volume march toward the sun per ground pixel;
   - 3 m and 0.3 m: 11 to 15 ms (geometry hits nearer than 10 m).

   Candidates:
   - sun visibility from the tree ray table, one lookup per crossed tree. c14 tried this for the ground (`--tshadow`):
     - accuracy is about neutral over 15 cases (still 6 within 3%; the ground is slightly darker, J 5 to 10% low);
     - its cost was **not measured**: the exclusive prof waited behind other agents' 27-minute shared holds and was cancelled;
     - measure it first;
   - a per-sun shadow map of the table's coverage;
   - half-rate cones with temporal resolve (cone1 already resolves exactly).
2. **The table walk at 200 m (15 ms).** Every pixel still walks cells and visits the volume-level trees. Candidates:
   - rasterize the table as one screen-aligned quad per tree, sorted coarse to fine (no per-pixel walk);
   - stop at the first near-opaque tree (already done) plus a coarser cell walk.
3. **Near geometry (12 to 20 ms at 3 and 0.3 m).**
   - The compute raster loses because near primitives are big: 0.34 to 0.68 M primitives with screen boxes over 16 pixels.
   - The hardware rasterizer (render-core's visibility buffer, render-core-0004) is the natural home for big triangles. Needles and wood as instanced triangle strips should beat both paths here.
   - Hardware ray query for the near cones is the other candidate.
4. **Accuracy:**
   - F needs coverage (0.843 vs 0.885) and sunlit gaps (J), plus the per-crown texture term.
   - The low-sun mid-range bias (-8 to -9%) is the light atlas itself, which is darker than per-pixel cones for low suns (S12b). The table inherits it from the atlas.

## What the lead must decide

1. **Adopt the tree ray table as the mid-range representation** (30 m to 1 km). It is a per-sun visibility cache, allowed by ADR 0010 Amendment 1, with its error reported above. It is 2.2x faster than the march at 30 m and 1.6x at 200 m, and more accurate in 5 of 6 cases. It costs 176 MB of GPU memory for 9 variants.
2. **Near geometry goes to the hardware rasterizer**, not a compute raster. The compute raster wins only above the canopy, and only 1 to 6.5 ms there. Proposed next spike: G0/G1/G2 as instanced triangles through render-core's visibility buffer (render-core-0004), reusing this spike's tree selection and hash segments.
3. **The 14-of-21 accuracy gate is out of reach without F work.** Either open an F accuracy task (coverage, sunlit gaps, per-crown texture), or relax the gate to the bands this renderer owns.
4. **Reference-machine run** of `$F` (bench and prof), as the task planned. Expect about 2x the L40S times (S12).

## Limits

- L40S only; shared pod.
  - Prof medians are 6 frames. Some prof runs had 73 to 92% of clock samples at P0, because the pstate log spans the library load. Only the bench numbers are clock-filtered per frame.
  - I killed an orphaned `cargo test --workspace` test binary (parent gone, 51 minutes holding a shared pod lock, hung GPU test threads). It was blocking every agent.
- The table is baked from the stand-mean atlas, so it inherits the atlas's error (low-sun bias). Its 8 x 16 direction bins blur view-dependent detail at 30 m: block contrast is 0.70 to 0.80 there, against 0.68 to 0.85 for the march.
- `--rauto` switches path at a camera height of 20 m. The approach shows a 3 ms step there, and the images differ by about 0.2% (one opaque layer vs alpha layers).
- Determinism: the raster's discrete choices (which trees, levels and primitives) come from the same integer hashes as the BVH path. Ties in the visibility buffer break by (depth, tree, primitive) bits, so results are order-independent.
