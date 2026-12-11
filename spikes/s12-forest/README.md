# Spike S12: a conifer forest from 16 km to one needle

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s12-forest-all-scales.md](../../tasks/spikes/s12-forest-all-scales.md). Contract measured against: ADR 0010 (Proposed) and research 07 (appearance prefiltering), on branch `worktree-agent-a73518e76b69fdd1f` when this ran.

**Question:** can one LOD chain render a fir forest from 16 km down to a single needle within budget, with brightness, colour, gaps and self-shadowing the same across every transition, for several sun angles and for the camera and eye observers?

**Answer (short):** RESULTS_SHORT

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
$L --shared $B bake                                   # far-field BRF + per-mip volume calibration from G0 tiles (GPU)
$L --shared ./refs.sh 32 side60 cam                   # brute-force references (any suns/observers/distances)
$L --shared ./ladder.sh eng 64 side60 cam             # engine at the same views
python3 analyze.py cmp ref-cam-side60-200 eng-cam-side60-200 --log results.jsonl
python3 analyze.py grid ladder.jpg 16km=ref-cam-side60-16000:eng-cam-side60-16000 ...
$L ./bench.sh base           # timing: exclusive lock, nvidia-smi every 100 ms, 2 x 700 frames
python3 report.py bench base --chart frametime.png   # keeps only frames whose window was all P0 at >= 2,500 MHz
$L --shared $B pop pop1      # S7 pop metric along the approach
$B ctest 3                   # per-tree directional coverage, geometry vs volume per mip (CPU)
# CPU smoke tests without the GPU (llvmpipe, 1 of 9 variants because of its 128 MB binding limit):
S12_CPU=1 S12_NVAR=1 $B eng t --dist 30 --res 320x180 --nof --frames 16
```

Outputs go to `$STW_DATA/spikes/s12/` (`img/` holds `.f32` with 8 floats per pixel: rgb, 1, coverage, J, ground flag, 0).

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
| F | stand material on the ground: BRF(sun zenith, view zenith, relative azimuth) + coverage + white-sky factor | baked from orthographic G0 tile renders at 5 cm pixels (two 51 m tiles) over 8 x 8 x 9 sun and view directions (structure and optics only, sun is a runtime input) | 2.5 to 4 km linear blend |

Transitions: G0 to G1 and G1 to G2 are continuous by hash (non-survivors fade out by hash threshold, survivors widen with the blend); G2 to V moves an explicit fraction `e = 3 - l` of G2 by hash while the volume holds `(l - 2)` of the density (one representation per element at full weight). Inside V the mip follows the footprint continuously.

**Shadows.** Each occluder scale is counted once. Below the cone start d0 = max(footprint / 2, 5 cm), geometry levels trace an any-hit shadow ray through the trees' own LOD geometry (contact shadows; without them G0 was 15.5% too bright against the reference). Beyond d0, sun visibility is a cone trace through the voxel mips with the sun's angular radius (penumbra comes out of the mip), sky visibility is 4 cones (Crassin et al. 2011). The volume level replaces the sub-d0 part with the measured visible-facet tables, and evaluates its cones at 4 opacity-quantile points per pixel. Every level, the ground and the far material are shadowed by the same volume, so camera and sun see consistent occluders at V and beyond.

## Results

RESULTS

## Limits (what this spike did not show)

LIMITS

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
