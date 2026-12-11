# Spike S12: a conifer forest from 16 km to one needle

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s12-forest-all-scales.md](../../tasks/spikes/s12-forest-all-scales.md). Contract measured against: ADR 0010 (Proposed) and research 07 (appearance prefiltering), on branch `worktree-agent-a73518e76b69fdd1f` when this ran.

**Question:** can one LOD chain render a fir forest from 16 km down to a single needle within budget, with brightness, colour, gaps and self-shadowing the same across every transition, for several sun angles and for the camera and eye observers?

**Answer (short):** No, not yet. The chain is complete and continuous (G0 needles, hash-pruned G1/G2, per-tree voxel volume V, baked stand material F), with no popping beyond 100 m and luminance within 5% of brute-force path tracing at 16 km, 200 m, 30 m, 3 m and 0.3 m in side light. It fails three gates: (1) the volume is too open as a stand at 1 to 4 km, so 1 km is +16 to +25% too bright and coverage 0.08 low; (2) hash transitions pop (S7 p99 5.6e-2 against 1e-4, all at 3 to 100 m); (3) the software ray-traced forest costs 104 to 407 ms p99 at 1080p between 4 km and 0.3 m against a 10 ms whole frame. Paths for each are in Limits.

## Rerun

```sh
cd spikes/s12-forest
export CARGO_TARGET_DIR=/data/stw/cargo-target/s12
cargo build --release --offline
B=$CARGO_TARGET_DIR/release/s12-forest
L=../../tools/gpu-lock
$B lib            # grow 9 S5c firs, needles, pruned levels, voxels, visible wood share (about 45 s, cached)
$B kfit           # volume coverage fit against full geometry (about 3 min CPU, cached)
$B sfit           # visible-facet shading tables of the volume level (about 1 min CPU, cached)
for r in 0 1 2 3 4 5 6 7; do $L --shared $B bake --row $r; done   # far-field BRF + per-mip V calibration from G0 tiles, one view-zenith row per short GPU hold (about 2.5 min each)
$B bake --merge
$L --shared ./refs.sh 32 side60 cam                   # brute-force references (any suns/observers/distances)
$L --shared ./ladder.sh eng 64 side60 cam             # engine at the same views
python3 analyze.py cmp ref-cam-side60-200 eng-cam-side60-200 --log results.jsonl
python3 table.py eng results.jsonl                    # whole table: every (observer, sun, distance) with refs
python3 report.py errors results.jsonl errors.png
python3 analyze.py grid ladder.jpg 16km=ref-cam-side60-16000:eng-cam-side60-16000 ...
$L ./bench.sh base           # timing: exclusive lock, nvidia-smi every 100 ms, 2 x 700 frames
python3 report.py bench base --chart frametime.png   # keeps only frames whose window was all P0 at >= 2,500 MHz
$L --shared $B pop pop3 --range 0 120   # S7 pop metric along the approach, in frame chunks (0..730)
$B ctest 3                   # per-tree directional coverage, geometry vs volume per mip (CPU)
# CPU smoke tests without the GPU (llvmpipe, 1 of 9 variants because of its 128 MB binding limit):
S12_CPU=1 S12_NVAR=1 $B eng t --dist 30 --res 320x180 --nof --frames 16
```

The whole GPU sequence as short lock holds is `run_gpu.sh`. Outputs go to `$STW_DATA/spikes/s12/` (`img/` holds `.f32` with 8 floats per pixel: rgb, 1, coverage, J, ground flag, 0).

## What was built

**Trees.** S5c growth (`growth.rs` is a copy of S5c `lib.rs` from branch `worktree-agent-a347950d40aa2e42e`, config `needles,ret,shade,fol`: shaded buds keep some vigour, retained needles count for branch retention). It grows a 5 x 5 stand of subalpine fir at 2.5 m spacing for 80 years; the inner 3 x 3 trees become 9 variants, 10.8 to 13.7 m tall, 1.04 M to 1.63 M needles each (12.4 M primitives in all). Stand LAI (one-sided needle area per ground area) is 4.3, against 1.8 with the S5b trees the spike started on (coordinator: S5b crowns too open) and 5.1 to 6.7 in the literature for subalpine fir. S5c trunks are a bit thick for their height (S5c's own caveat); not corrected here. Needles are flat strips (S5b phyllotaxis), wood is cylinders. Placement: 2.5 m cells, a tree survives with probability 0.78 (1,248 stems/ha), jitter, rotation, scale 0.85 to 1.15, variant, all from integer hashes of the cell (identical in Rust and WGSL; stand-in for `ObjectKey` on level-22 cells).

**Renderer.** One WGSL compute shader, software BVH ray tracing for every level and for the reference (no rasterizer), so reference and engine share geometry, placement and optics exactly. Optics: needle reflectance (0.040, 0.085, 0.032), transmittance (0.012, 0.045, 0.008), bark 0.16/0.13/0.11, ground 0.12/0.10/0.075, sun 0.2666 deg radius, uniform sky.

**Reference.** Path tracer over full needle geometry (G0) of every tree, sun disc sampled explicitly, sky, bounces with Russian roulette, 32 jittered samples per 960x540 pixel (each covers 2x2 pixels of 1080p). AOVs: coverage C, sunlit-and-visible ground J. `--direct` keeps only single scattering (the engine has no multiple scattering; this separates that error from LOD error).

**LOD chain (engine), level per tree from its nearest point's footprint** `l = 0.5 log2(c x footprint / needle width)`, a pure function of camera state (no hysteresis):

| Level | Representation | Prefilter from the level below | Switch (1080p camera, c = 1) |
|---|---|---|---|
| G0 | every needle | none | to 1.3 m |
| G1 | 1/4 of needles by hash, widened 4x (area kept) | Cook et al. 2007 stochastic simplification | 1.3 to 5 m |
| G2 | 1/16 of needles, widened 16x; wood kept | same | 5 to 21 m |
| V | per-tree voxel volume, 5 cm to 1.6 m in 6 mips, SGGX diagonal, coverage-fitted | extinction measured by 8x8 rays per axis through G0 per voxel (keeps clumping inside a voxel); mips by the exact axis-ray transmittance prefilter; a sigma scale per (variant, mip, zenith) fitted so each tree's directional coverage equals G0 (`kfit.rs`); wood share from G0 first hits (`visible_wood`); shading from tables measured on G0 first hits (`sfit.rs`); radiance calibrated per (mip, sun and view direction) against G0 tiles (`bake`) | 21 to 84 m in, everything beyond |
| F | stand material on the ground: BRF(sun zenith, view zenith, relative azimuth) + coverage + white-sky factor | baked from orthographic G0 tile renders at 5 cm pixels (two 25.6 m tiles, 1 sample per pixel) over 8 x 8 x 9 sun and view directions (structure and optics only, sun is a runtime input) | 2.5 to 4 km linear blend |

Transitions: G0 to G1 and G1 to G2 are continuous by hash (non-survivors fade out by hash threshold, survivors widen with the blend); G2 to V moves an explicit fraction `e = 3 - l` of G2 by hash while the volume holds `(l - 2)` of the density (one representation per element at full weight). Inside V the mip follows the footprint continuously.

**Shadows.** Each occluder scale is counted once. Below the cone start d0 = max(footprint / 2, 5 cm), geometry levels trace an any-hit shadow ray through the trees' own LOD geometry (contact shadows; without them G0 was 15.5% too bright against the reference). Beyond d0, sun visibility is a cone trace through the voxel mips with the sun's angular radius (penumbra comes out of the mip), sky visibility is 4 cones (Crassin et al. 2011). The volume level replaces the sub-d0 part with the measured visible-facet tables, and evaluates its cones at 4 opacity-quantile points per pixel. Every level, the ground and the far material are shadowed by the same volume, so camera and sun see consistent occluders at V and beyond.

## Results

All numbers from binary `s12-v7b` (built from commit a79aa34), data in `/data/stw/spikes/s12/results-v7.jsonl`, `pop-pop4-*.csv`, `bench-v7.csv`. Engine at 960x540 with LOD chosen for 1080p (each pixel = 2x2 of 1080p), 64 frames accumulated; reference 32 samples per pixel. Suns (elevation, azimuth from the view direction): side60 = 60 deg up, 90 deg to the side; low20 = 20 deg up, 135 deg (behind and to the side); hot40 = 40 deg up, directly behind the camera, so the hotspot sits at the image centre. The camera looks 40 deg down with a 60 deg vertical field of view at every distance; the eye observer has a 9 deg field of view.

**Appearance per distance band** (mean_rel = engine / reference - 1 in luminance; dE = mean CIE76 colour difference; C = view coverage; J = sunlit visible ground; b16 = 16x16 block-mean error in 8-bit levels, reference noise 1.0; contr = block contrast ratio engine / reference):

| obs | sun | dist | mean_rel | dE | C ref | C eng | J ref | J eng | b16 | contr |
|---|---|---|---|---|---|---|---|---|---|---|
| cam | side60 | 16 km | +0.023 | 2.88 | 0.885 | 0.842 | 0.030 | 0.000 | 3.1 | 0.88 |
| cam | side60 | 4 km | +0.138 | 5.39 | 0.886 | 0.805 | 0.030 | 0.038 | 7.9 | 1.29 |
| cam | side60 | 1 km | +0.247 | 6.94 | 0.886 | 0.801 | 0.030 | 0.076 | 15.1 | 0.90 |
| cam | side60 | 200 m | -0.037 | 2.91 | 0.886 | 0.894 | 0.029 | 0.026 | 2.5 | 0.92 |
| cam | side60 | 30 m | +0.046 | 1.76 | 0.877 | 0.884 | 0.030 | 0.027 | 5.8 | 1.00 |
| cam | side60 | 3 m | -0.015 | 2.54 | 0.897 | 0.895 | 0.025 | 0.024 | 7.0 | 0.97 |
| cam | side60 | 0.3 m | +0.034 | 3.28 | 0.982 | 0.982 | 0.006 | 0.006 | 19.4 | 1.00 |
| cam | low20 | 16 km | -0.040 | 3.04 | 0.885 | 0.842 | 0.006 | 0.000 | 4.9 | 0.81 |
| cam | low20 | 4 km | +0.009 | 3.52 | 0.886 | 0.805 | 0.006 | 0.016 | 8.0 | 0.76 |
| cam | low20 | 1 km | +0.180 | 4.87 | 0.886 | 0.801 | 0.006 | 0.028 | 13.6 | 0.83 |
| cam | low20 | 200 m | +0.066 | 2.51 | 0.886 | 0.894 | 0.006 | 0.005 | 7.5 | 0.90 |
| cam | low20 | 30 m | +0.082 | 2.21 | 0.877 | 0.884 | 0.007 | 0.006 | 9.4 | 0.87 |
| cam | low20 | 3 m | +0.038 | 2.19 | 0.897 | 0.895 | 0.004 | 0.004 | 11.9 | 0.86 |
| cam | low20 | 0.3 m | -0.072 | 2.38 | 0.982 | 0.982 | 0.001 | 0.001 | 12.1 | 0.91 |
| cam | hot40 | 16 km | -0.011 | 2.25 | 0.885 | 0.842 | 0.020 | 0.000 | 1.3 | 0.99 |
| cam | hot40 | 4 km | +0.053 | 3.47 | 0.886 | 0.805 | 0.020 | 0.029 | 4.7 | 1.16 |
| cam | hot40 | 1 km | +0.157 | 4.84 | 0.886 | 0.801 | 0.020 | 0.056 | 10.3 | 0.92 |
| cam | hot40 | 200 m | +0.025 | 2.22 | 0.886 | 0.894 | 0.020 | 0.019 | 4.2 | 0.83 |
| cam | hot40 | 30 m | +0.086 | 2.01 | 0.877 | 0.884 | 0.021 | 0.020 | 7.7 | 0.89 |
| cam | hot40 | 3 m | +0.025 | 1.76 | 0.897 | 0.895 | 0.025 | 0.024 | 8.7 | 0.88 |
| cam | hot40 | 0.3 m | -0.025 | 1.44 | 0.982 | 0.982 | 0.003 | 0.003 | 10.9 | 0.89 |
| eye | side60 | 16 km | +0.014 | 2.44 | 0.850 | 0.835 | 0.039 | 0.000 | 2.7 | 0.63 |
| eye | side60 | 4 km | +0.012 | 2.74 | 0.851 | 0.832 | 0.039 | 0.004 | 4.7 | 0.67 |
| eye | side60 | 1 km | -0.015 | 2.83 | 0.852 | 0.858 | 0.038 | 0.035 | 4.5 | 0.85 |
| eye | side60 | 200 m | +0.019 | 1.74 | 0.850 | 0.861 | 0.039 | 0.034 | 7.2 | 0.90 |

Ladder images: `gallery/2026-12-10/392-s12-ladder-side60.jpg`; error chart `393-s12-errors.png`.

**ADR 0010 gates:**

| Gate | Result |
|---|---|
| Mean error <= 3%, worst <= 8% | Fails. Within 3% in 11 of 25 cells; worst +24.7% (1 km side60). The eye observer passes (within 2%) at every distance it was run. |
| C within 0.01 or 5% | Passes at 200 m and below (within 0.01). Fails at 1 and 4 km (0.80 vs 0.89, -9.5%); 16 km -4.9% (passes on the relative test). |
| J at the hotspot within 10% | Passes at 200 m to 0.3 m (-5%). Fails at 1 and 4 km (+45 to +180%, ground shows through the too-open volume); F writes no J. |
| Block contrast 0.9 to 1.1 | Passes in 10 of 25 cells; low20 and hot40 near range sit at 0.83 to 0.91, 4 km side60 at 1.29. |
| <= 0.5 levels per handoff, <= 2 cumulative (16x16 blocks) | Cannot be confirmed: reference block noise is 1.0 level at 32 spp (two seeds). Block error is 1.3 to 19 levels, far above 2, including at 0.3 m where engine and reference use the same geometry, so most of it is per-pixel shading difference (no multiple scattering, sky cones, trunk shading), not LOD. |
| Each shadow scale once, no baked lighting | Holds by construction: contact rays below d0, cones above; F and V calibrations are ratios with the sun as a runtime input. |
| One representation per element at full weight | Holds for G0 to V (hash split); violated by the V to F linear blend at 2.5 to 4 km. |
| Hash transitions | Yes; but abrupt per element, hence the pop failure below. |
| LOD a pure function of camera state | Yes, no hysteresis. |

**Popping (S7 definition, 730-frame approach 16 km to 0.3 m, 960x540):** pixels with pop > 2 levels p99 over frames 5.6e-2, max 5.7e-2, gate 1e-4: fails by 560x. By band, mean fraction: 0.3 to 3 m 0.0008, 3 to 10 m 0.016, 10 to 30 m 0.046, 30 to 100 m 0.018, beyond 100 m exactly 0. Mean pop 0.18 levels against camera motion of 21 levels per frame.

**Frame time** (forest pass, 1920x1080, RTX 4070 SUPER, exclusive gpu-lock, frames at full clock only: 989 of 1400, median 2730 MHz; desktop in use with four monitors): chart `394-s12-frametime.png`.

| Band | 16 km | 4 km | 1 km | 200 m | 30 m | 3 m | 0.3 m |
|---|---|---|---|---|---|---|---|
| p50 ms | 0.17 | 107 | 187 | 252 | 329 | 103 | 91 (all frames) |
| p99 ms | 0.17 | 139 | 206 | 353 | 407 | 144 | 104 (all frames) |

No band between 4 km and 0.3 m is within budget; the far material alone (16 km) is. Not profiled per pass.

**Verdict.** The representation chain holds up as a design: every level is derived from the one below by measurement, mean luminance at 200 m and closer (geometry levels and fine voxels) is within 9% of brute force for every sun, and the eye observer's narrow view passes the mean gate at every distance. It is not ready for the engine. Three things must change before an engine forest layer copies it: a stand-level volume fit (or non-exponential transmittance) for 0.5 to 4 km, per-element hash fades to clear S7, and a renderer that is 15 to 40x cheaper (hardware ray tracing or rasterized G levels plus a much shorter volume march). The far-field material is the one piece that is cheap and accurate enough to use as is, once its V blend is replaced by a per-tree hashed handoff.

## Limits (what this spike did not show)

- **The F handoff blends two full representations** (V and F, linearly over 2.5 to 4 km): a known ADR 0010 rule 5 violation. A hash-based tree-to-material handoff (each tree switches at its own hashed distance, F holds the rest) is the fix, not built.
- **The volume level needs a large fitted correction.** Its own shading (measured visible-facet tables, cone shadows at 4 opacity quantiles) is still 10 to 25% too bright at fine mips and up to 2.5x at coarse mips for some directions; the per-mip calibration against G0 (`bake`) carries the difference. It is fitted against the finer level as ADR 0010 rule 9 allows, but it means the V model itself is not right: an exponential volume of independent voxels cannot hold the correlation between facet orientation, depth in the crown and sun visibility. Vicini et al. 2021's non-exponential transmittance, or a per-voxel visible-radiance prefilter (Loubet and Neyret 2017), is the next step.
- **Hash transitions pop.** Elements cross the hash threshold abruptly (no per-element fade), so the S7 pop gate (pixels with pop > 2 levels <= 1e-4 at p99) fails by two orders of magnitude between 3 and 100 m. Cook et al. 2007 fade each element over a short hash window; not built.
- **No multiple scattering in the engine.** The single-scattering reference is 5.4% darker than the full one at 30 m; G0 with contact shadows happens to land on the full reference.
- **Sky light** at geometry levels has no contact occlusion (4 cones from d0); at V it is calibrated.
- **The F table (8 x 8 x 9 directions) cannot resolve the hotspot** (half-width 1 to 5 degrees, Breon et al. 2002), and F writes no sunlit-ground AOV, so J is 0 beyond 4 km by construction.
- **Reference noise:** at 32 samples per pixel the 16 x 16 block-mean noise of the reference is 1.0 8-bit level (two seeds), above ADR 0010's 0.5-level per-handoff gate, so the handoff gate cannot be confirmed at this sample count; the cumulative and mean gates can.
- **One stand:** flat ground, one species, 9 variants, uniform sky, no atmosphere, no wind. Stand LAI 4.3 against 5.1 to 6.7 measured for subalpine fir; S5c trunks thick.
- **f32 precision:** three bugs found, all fixed in the reference: shadow rays from hit points rounded at km distances self-intersected (e14); the textbook ray-cylinder quadratic cancels catastrophically for far ray origins, so twig and branch hits became random beyond about 10 m (e15, now solved from the ray's closest approach to the segment midpoint; any other code using the same formula, S5c included, should check); the reference rebases the world origin to the hit's placement cell and re-traces the last 4 cm (e16). The engine uses plain f32 traces and was not shown to need the rebase.
- **The engine lighting model is 20 to 35% too bright even at full G0 geometry** against the path-traced reference when the contact-shadow radius is small (e17): the sky cones through the voxel mips are the larger part, the sun cone about 7%. V and F are calibrated against engine G0, so the chain is consistent with itself but carries this bias; the ladder hides it at 30 m to 3 m because contact shadows cover most of the crown there.
- **The volume is too open as a stand at coarse voxels** (e19): each tree's mean directional coverage is fitted to G0, yet a stand of V trees seen at 1 to 4 km covers 0.80 against 0.89 (up to 0.16 lower in the farthest image rows), and the sunlit ground showing through makes 1 km +16 to +25% too bright. Matching the mean per tree does not match where in the crown the opacity sits; a stand-level fit against G0 tiles per (mip, view zenith) is the next step.

## Research used

- **Loubet and Neyret 2017**, "Hybrid mesh-volume LoDs for all-scale pre-filtering of complex 3D assets", CGF 36(2):431-442, [doi 10.1111/cgf.13138](https://diglib.eg.org/handle/10.1111/cgf13138): keep surfaces larger than the footprint as meshes, voxelize sub-resolution detail into a microflake medium with occlusion-preserving voxelization. S12's V level is this split with trunks kept only in G levels; its occlusion-preserving voxelization is replaced here by measuring each voxel with rays through the real needles plus the coverage fit. A 2022 follow-up notes that HybridLoD over-blurs leaves at coarse scales because it relies more and more on the volume: same symptom as the block-contrast loss measured here.
- **Vicini, Jakob, Kaplanyan 2021**, "A non-exponential transmittance model for volumetric scene representations", TOG 40(4) 136, [rgl.epfl.ch](https://rgl.epfl.ch/publications/Vicini2021NonExponential): exponential transmittance cannot represent correlated visibility, so volumes bloat silhouettes and leak light. S12 measured exactly this: per-voxel exponential coverage is 8 to 28% too high for oblique rays because flat needle sprays line up gaps across voxels (`kfit-v1.jsonl`). The coverage fit is the cheap mean correction; their parametric transmittance is the proper fix to try next.
- **Heitz, Dupuy, Crassin, Dachsbacher 2015**, "The SGGX microflake distribution", TOG 34(4): projected area sqrt(w^T S w); S12 uses the diagonal (vertical / horizontal) form.
- **Cook, Halstead, Planck, Ryu 2007**, "Stochastic simplification of aggregate detail", TOG 26(3): hash pruning with area compensation (G1, G2).
- **Bruneton and Neyret 2012**, "Real-time realistic rendering and lighting of forests", CGF 31(2):373-382, [diglib.eg.org](https://diglib.eg.org/handle/10.1111/v31i2pp373-382): near trees individually, far forest as a view-, light- and location-dependent shader map on the terrain accounting for sub-pixel effects. S12's F level is that idea with a BRF table baked from the volume level instead of analytic.
- **Crassin, Neyret, Sainz, Green, Eisemann 2011**, "Interactive indirect illumination using voxel cone tracing", CGF 30(7): cone-traced visibility through a voxel mip pyramid.
- **Nilson 1971; Ross 1981; Li and Strahler 1992; Ni et al. 1999 (GORT)**, via research 07 section 7: gap fraction exp(-G Omega LAI / cos theta), clumping, and the geometric-optics crown model recommended for the level S12 did not build (per-tree analytic crown between V and F).
- **Octahedral impostors** (Brucks 2018), **Nanite Foliage** (UE 5.7), Horizon Forbidden West and MSFS vegetation, via research 07 section 6: UE's per-cluster triangles-or-voxels choice is the same split as G2 to V; impostors were not built because they bake view sampling and give no self-shadowing for a moving sun (research 07 section 9.1). No primary source was found for HFW's or MSFS's far-vegetation LOD.
- **Bréon et al. 2002**, via research 07: forest hotspot half-widths 1 to 5 degrees, which the F table's 8 x 8 x 9 direction bins cannot resolve.
