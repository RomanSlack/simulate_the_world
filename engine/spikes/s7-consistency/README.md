# Spike S7: the consistency contract, measured

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s7-consistency-contract.md](../../tasks/spikes/s7-consistency-contract.md). Terrain, generator, selection rule and shading are S1's ([s1-live-geometry](../s1-live-geometry/README.md), identical to S1b's `noise.wgsl`), extended with two fixes.

## Rerun

```sh
./run.sh --quick     # about 1 minute: 500 nodes per level, 960x540 zooms, writes ../../out/s7/
./run.sh             # full: 10^4 nodes per level, both zooms at 1920x1080, 4 variants, 2 local videos (about 25 min on a loaded machine)
python3 charts.py    # gallery charts and the before/after sheet (add --quick after a quick run)
```

Single pieces: `s7-consistency contract [--nodes N] [--quick]`, `s7-consistency zoom --path dive|orbit --variant s1|zm|morph|zm-morph [--quick] [--save F,F] [--video]`.

No GPU timings are reported, so nothing here needs `tools/gpu-lock`. The machine had load average 22 to 42 from unrelated work; that only affects run time.

## What it measures

**Variants.** `s1`: S1 unchanged (ridged octaves 2 to 7 are `0.55 - |n|`). `zm`: ridged octaves become `mu_o - |n|` with `mu_o = E|n|` measured per octave (4 x 10^6 samples over a 2^31 lattice range: 0.2486 to 0.2491), and the removed expectation (660.6 m) is added once as a constant at every level, so levels 5 and finer are the S1 surface exactly and only levels 0 to 4 change. `morph`: S1 plus CDLOD-style geomorphing (each vertex blends from the parent's rendered surface, interpolated along S1's triangle diagonal, to its own, height and normal, with a factor that is 0 at the parent's split threshold and 1 when the parent cell projects to 1.6x the target). `zm-morph`: both.

**1. CPU contract (analytic, `contract`).** For each parent level 0 to 19: 10^4 random nodes (all nodes where fewer exist). For each node, evaluate the parent's rendered surface and the union of its four children over the same footprint exactly as the GPU draws them (9 x 9 vertex grids, S1's diagonal, central-difference vertex normals, barycentric interpolation), at 64 x 64 points, and shade each point with S1's fragment shader minus fog (same sun, albedo from height and slope). Per node: change in mean height, mean unit normal (angle), roughness (1 - |mean unit normal|), RMS slope, mean albedo, mean shaded luma (Rec. 709 on sRGB-encoded values, 8-bit). Per level: mean over nodes (the bias), sd, p95.

**2. GPU popping (`zoom`).** Two camera paths at 1920x1080, 4 px target, S1's selection rule and fog:
- `dive`: 160 km to 120 m distance toward one point, 480 frames, 1.5% closer per frame; levels 5 to 17 split.
- `orbit`: 5,000 km to 100 km, 240 frames; levels 0 to 5 split. This is the only regime where S1's ridged bias acts, because the selection splits a level-L node when it is about 32 px on screen.

Every frame is rendered three times from the same camera: with last frame's node selection (A), this frame's (B, the real frame), and a reference one level finer everywhere (target 2 px, R). Then:
- **pop** = |Y'(B) - Y'(A)|: the change caused only by nodes splitting or merging.
- **motion baseline** = |Y'(B of last frame) - Y'(A)|: the change caused only by the camera (same selection).
- **pop_px**: per pixel whose level changed, depth change along the ray converted to a vertical shift with the surface normal, projected to pixels.
- **screen-space contract** = mean over all-terrain 16 x 16 blocks of Y'(R) - Y'(B), attributed to the level drawn in B: the GPU form of "render node, render children, downsample, compare".

## Results (2026-12-10)

### CPU contract, per level (10^4 nodes per level)

The +289 m is reproduced exactly: S1's octave 3 ridged transform has a mean of 0.3216 of its 900 m amplitude over the root (procgen-core's replica said 0.30 to 0.32). The rendered level 0 to 1 split moves the mean by **+313.6 m**, more than 289, because the 8 x 8 level-0 mesh samples octave 2 only at its lattice points and half-points, and gradient noise is exactly zero at lattice points, so `0.55 - |n|` is sampled at its maximum there.

| Parent level | S1 height bias (% of parent cell) | zm height bias | S1 luma bias per split (8-bit) | zm luma bias | Mean normal change, p95 over nodes |
|---|---|---|---|---|---|
| 0 (one node) | **+1.91** (+313.6 m) | +0.26 (+42.6 m) | **+3.71** | -0.03 | 0.007 deg |
| 1 | **+1.39** (+113.7 m) | -0.27 | +0.28 | -0.08 | 0.08 |
| 2 | **+1.38** | -0.27 | -0.05 | -0.14 | 0.17 |
| 3 | **+1.36** | -0.30 | -0.12 | -0.17 | 0.20 |
| 4 | **+1.36** | -0.30 | -0.15 | -0.17 | 0.22 |
| 5 | -0.52 (same surface) | -0.52 | -0.19 | -0.19 | 0.25 |
| 6 to 19 | -0.16 to 0.00 | same | -0.22 to -0.14 | same | 0.16 to 0.28 |

- **Zero-mean fix:** the height bias drops from 1.36 to 1.91% of a cell to at most 0.30% at levels 0 to 4, and the level-0 brightness jump from +3.7 to -0.03 levels. Max over all levels: 0.52%, at level 5, in both variants.
- **The residual is a sampling effect, not the octave mean.** Vertex grids are aligned with the power-of-two noise lattices, and a node includes octaves down to 2 samples per wavelength (S1's `o <= level + 2`). At 2 samples per wavelength a ridged octave is sampled at fixed phases where |n| is not representative, so the mesh mean differs from the function mean by 1 to 5% of the octave amplitude even when the function is zero-mean. Plain octaves are unaffected in the mean.
- **Mean normal** never moves more than 0.012 deg in aggregate and 0.28 deg at p95 per node. The terrain README's "mean normal <= 1 degree" passes trivially and cannot fail for isotropic noise.
- **Roughness grows at every level, and that darkens the image.** RMS slope goes from 0.004 (level 0) to 0.276 (level 20) because S1's amplitude table adds the same slope (about 0.055 x the gradient) per octave. Every split adds unresolved slope variance to a surface that the parent shaded with one smooth normal; under a fixed sun and Lambert shading the children are darker on average: **-0.14 to -0.22 levels per split at every level from 5 to 19**, in both variants. Over the 20 levels: zm drifts by **-3.0 levels**; S1 drifts +4.0 up to level 1 then back down and ends at +1.3, which is a coincidence of two errors cancelling, not consistency. The mean albedo term is flat after level 1 (S1's slope ramp to rock starts at 1 - n.z = 0.25, which this surface almost never reaches; 0% of samples exceed 0.35).

### GPU popping (1920x1080, 4 px target, fog as S1)

Luma in 8-bit sRGB levels. "Pop" is the mean |dY'| over terrain pixels, averaged over frames; the baseline is the same quantity for camera motion alone.

| Zoom | Variant | Pop, mean per frame | Pop, worst frame | Camera-motion baseline | Pixels with pop > 2 levels, p99 over frames | pop_px p99, worst frame |
|---|---|---|---|---|---|---|
| dive (levels 5 to 17) | S1 | 0.021 | 0.138 | 2.91 | 0.67% | 0.055 px |
| | zero-mean | 0.021 (identical: same surface at levels >= 5) | 0.138 | 2.91 | 0.67% | 0.055 px |
| | geomorph | 0.00003 | 0.0002 | 2.47 | 0.0002% | 0.0006 px |
| | **zero-mean + geomorph** | **0.00003** | **0.0001** | 2.47 | **0.0002%** | 0.0006 px |
| orbit (levels 0 to 5) | S1 | 0.030 | **2.65** (the level 0 to 1 split) | 1.60 | 0.42% | 0.063 px |
| | zero-mean | 0.020 | 0.45 | 1.56 | 0.42% | 0.054 px |
| | geomorph | 0.000015 | 0.001 | 1.43 | 0.0001% | 0.0004 px |
| | **zero-mean + geomorph** | **0.000018** | **0.002** | 1.38 | **0.0001%** | 0.0004 px |

- **The +289 m bug is visible exactly once per zoom, and only as colour.** At the level 0 to 1 split (camera 3,900 km out, the 131 km root is 31 x 31 px) every root pixel brightens by 2.35 levels on average, up to 17: a pop of 2.65 per terrain pixel, larger than the camera-motion change in that frame (1.9). The zero-mean fix cuts it to 0.35 (7.6x). Geometrically the same split moves the surface by 0.08 px (CPU contract): at a 4 px target a 1.4 to 1.9% height bias is 0.05 to 0.08 px. On a planet the same thing happens at whatever levels the ridged octaves live, at the same relative size.
- **Most visible popping is not the bias, it is the hard octave cutoff.** In the dive (levels 5 to 17, where S1 and zero-mean are the same surface) each split adds a full-amplitude octave whose slopes change the shading: changed pixels move by 1.1 to 1.4 levels on average, 4 levels at p99.9, up to 29 to 68 in single pixels. Zero-mean does nothing here; geomorphing removes it (mean pop down about 700x in the dive and 1,700x in the orbit; the remaining per-pixel maxima are single crack pixels at T-junctions, which neither S1 nor this spike handles).
- **The geometric pop metric misses all of it.** `pop_px` p99 is 0.055 px for S1, far under the terrain README's 0.5 px gate, while the shading pops are plainly visible in `131-s7-popping-before-after.jpg`. At a 4 px target, terrain popping is a shading problem.
- **The GPU agrees with the CPU contract.** Signed luma change of split pixels, GPU vs CPU: orbit, S1 level 0 to 1 +2.35 vs +3.71 (fog attenuates), level 1 to 2 +0.20 vs +0.28, then -0.04 to -0.15 vs -0.05 to -0.19; dive, levels 5 to 16: -0.14 to -0.30 vs -0.15 to -0.22.
- **Geomorphing alone hides the contract violation instead of fixing it.** In the orbit zoom the screen-space contract (one-level-finer reference minus frame, 16 x 16 block means) at level 1 is +0.21 for S1, **+0.41 for geomorph only**, -0.03 for zero-mean and -0.05 for both. With geomorph only there is no pop, but the coarse levels are still wrong and the error drifts in continuously. A temporal metric cannot see that; the contract metric does.
- The roughness darkening appears on the GPU as a screen-space contract of -0.26 to -0.27 levels in the dive in every variant: with geomorphing it is still there, just smooth.

## Verdict

- **The consistency contract works as a metric, and the known bug is real, reproduced and fixed.** S1's height bias is 1.36 to 1.91% of a cell at levels 0 to 4 (+313.6 m at the root split, +289.5 m of it from octave 3); zero-mean ridged octaves bring every level to 0.52% or less and the root-split colour jump from +3.7 to -0.03 levels.
- **But the bias was never S1's main source of popping**, and zero-mean alone barely changes what you see (one split per zoom, 31 px wide). Visible popping comes from adding each octave at full amplitude. **Geomorphing (height and normal blended from the parent's rendered surface over a 1.0x to 1.6x projected-size range) removes popping by 700x or more.** Both fixes are needed: zero-mean so the levels agree, morphing so the transition is continuous. The morph needs a second, 7 x 7 height evaluation at the parent level per cluster (GPU cost not measured).
- **The contract as written in the terrain README is incomplete.** Height bias (1% of cell) and mean normal (1 deg) do not catch the largest remaining inconsistency: unresolved roughness darkens every split by 0.14 to 0.22 levels, -3.0 levels over 20 levels after the fix. That is the "appearance jump between bands" of ARCHITECTURE section 4 in its smooth form. The fix is to shade coarse nodes with the normal distribution of the detail they omit (LEAN or Toksvig-style slope variance from the octave amplitude table, which is known analytically). Not attempted here.

### Recommended bench metrics and thresholds

1. **`terrain/consistency_height_bias`** (unit bench, CPU or compute, about 30 s): per level, 10^4 random nodes (all if fewer), parent vs union of children over the parent footprint, evaluated **as rendered** (mesh and interpolation, not the continuous function), 64 x 64 points per node. Metric: |mean over nodes of (children - parent) mean height| / parent cell size. **Gate: <= 1% at every level.** S1 fails at levels 0 to 4 (1.36 to 1.91%), zero-mean passes (max 0.52%); the standard error at 10^4 nodes is under 0.002%. Report per level, never only end to end (S1's errors partly cancel).
2. **`terrain/consistency_luma_bias`** (same bench, with the layer's real shading at the bench sun): mean change in shaded luma per split, 8-bit sRGB. **Gate: |bias| <= 0.5 levels at every level** (S1 fails at the root with 3.7; both variants are within 0.22 elsewhere). **Tracked target, not yet a gate: cumulative |drift| <= 2 levels over the levels the Dive traverses** (zero-mean ends at -3.0, S1 peaks at +4.0); make it a gate once coarse nodes shade with the omitted roughness.
3. **`terrain/pop_luma`** (Dive path; replaces pixel displacement as the gate): render every bench frame a second time with the previous frame's node selection and the same camera; pop = |dY'|. **Gate: fraction of pixels with pop > 2 levels <= 1e-4, at p99 over frames**; also report pop over camera-motion ratio. S1 fails (6.7e-3), geomorph passes (2.4e-6). Needs the renderer to keep last frame's selection buffer, which a GPU-driven pipeline double-buffers anyway.
4. Keep `terrain/pop_px_p99 <= 0.5 px` as a sanity check only: S1 passed it at 0.055 px. The "mean normal <= 1 deg" check is free but cannot fail for isotropic noise.

## Limits of this test (read before trusting it)

- **No real appearance statistics exist yet.** Albedo here is S1's placeholder (a function of height and slope); there is no vegetation, no texture, no shadows or occlusion, no specular, no atmosphere beyond fog. The contract that matters most later (a forest at 10 km with the colour, coverage, shadowing and transmittance of the trees you land among; grass density thinning by hash; impostor vs geometry) is untested. The bench must call each layer's **real** shading and coverage functions, so in the engine it belongs on the GPU, not in a CPU copy of a shader as here.
- **Means hide spread and texture.** A bias of zero allows +x here and -x there. Per node, children differ from the parent by about 0.17% of a cell (sd, level 5) because new detail is new; that is physical and not gated. Mean statistics cannot see changes in contrast, anisotropy or feature shape that keep the mean.
- **Heightfield, flat root, one seed, one amplitude table** (S1's, which adds equal slope per octave, so roughness grows without bound; a measured lidar spectrum from `terrain-0007` will change the darkening rate). No data levels (area-weighted data pyramids satisfy the height contract by construction), no planet curvature, no face edges.
- **The mesh-sampling residual is specific to lattice-aligned grids.** Octaves at exactly 2 samples per wavelength are sampled at fixed phases where gradient noise is zero; zero-mean in expectation does not make them zero-mean on the mesh. Adding octaves at 4 samples per wavelength (or phase-offset lattices) should remove most of the 0.3 to 0.5% residual. Not tested.
- **Popping sources not covered:** residency lag (S1b's one-frame delay), streaming misses, material or shadow LOD, cracks at T-junctions (single sky pixels still toggle with geomorphing, up to 68 levels in one pixel), merges when zooming out (both zooms only zoom in; the morph is symmetric but merges were not measured).
- Fog (S1's) attenuates far pops by about a third; the bench should measure with the shipped fog and once without.
- The `pop_px` conversion assumes a locally planar surface shifted vertically; it is wrong at occlusion edges (clamped at 100 px; p99 and p99.9 are robust to it).
- No GPU timings were taken.

## Files

- `src/terrain.rs`: CPU replica of S1's generator, the zero-mean variant, octave statistics.
- `src/contract.rs`: the CPU contract metric (parent vs children as rendered, S1 shading).
- `src/main.rs`: `contract` and `zoom` (S1 selection, three renders per frame, pop and screen-space contract metrics).
- `src/generate.wgsl`, `src/render.wgsl`: S1's shaders plus zero-mean, parent-surface output and geomorphing.
- `run.sh`, `charts.py`. Outputs in `../../out/s7/` (not in git); gallery entries 130 to 133.

