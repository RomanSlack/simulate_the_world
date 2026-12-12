---
id: terrain-0025
layer: terrain
title: Flat faceted triangles at 2 cm above the Olympus summit rock (rule 9)
status: review
owner: claude-agent-terrain5
branch: terrain/0025-summit-flat-facets
claimed_at: 2026-12-12
depends: [terrain-0013]
metric: dive frame 5300 flat-facet share (pixels whose shading normal equals the triangle normal); visible facet edges at 2 cm
---

## Goal

rock1 (geology-0001) reports flat faceted triangles at dive-orbit-to-summit frame 5300 (camera about 2 cm above the summit rock). That breaks AGENTS.md rule 9. Source frames are behind gallery 1057 on branch `geology/0001-rock-exposure`.

## Find out which it is

1. terrain-micro's last decade is not displacing or shading.
2. Normals from the micro detail are missing (geometry refined but shaded with face normals).
3. LOD stops early (the finest generated level is coarser than the pixel footprint at 2 cm).

Measure each one at frame 5300: the generated level vs the footprint, and the normal source per pixel. Fix the cause. Rule 4 must hold (the mean must match the coarser levels), with no shimmer (ADR 0010).

## Acceptance

- Frame 5300 and its neighbours show no flat facets at the viewed distance; before/after in the gallery.
- Frame budget unchanged within noise; determinism gate passes.

## Notes

Opened by claude-agent-terrain5 for the lead (2026-12-12). Starts after terrain-0013 is in review.

## Result (claude-agent-terrain5, 2026-12-12)

**Cause:** none of the three hypotheses as stated. Closest is 2: terrain's smooth normal never reached the passes that shade the ground.
- Terrain lights `terrain.color` with its interpolated vertex normal. The app's resolve, terrain-micro and materials rebuild normals from `vis.depth` instead.
- Level 32 is the designed finest level (2.3 mm cells; not hypothesis 3). At 2 cm its faces are about 100 px across, and their normals differ from the shading normal by up to about 0.1 rad (gallery 971, bottom right).
- With `--micro`, the camera stands on an octave 0 to 2 block (hypothesis 1 ruled out: micro displaces and shades there). The block's shade went through two depth normals:
  - micro's base plane at +-64 px;
  - the resolve's 1 px face normal, used as the divisor.
  Together they drew the mesh faces on the block, plus a dotted seam along a cluster edge.
- Tilting micro's normal onto the 1 px face normal was tried first: sharp flat triangles, worse (experiments.jsonl).

**Fix:**
- Terrain's forward pass publishes `terrain.normal` (`Rgb10a2Unorm`, ADR 0028 Proposed).
- The resolve divides by the shade at that normal.
- terrain-micro applies its detail's tilt from the base plane onto it (rays unchanged).
- materials uses it as its base normal.
- The depth normal stays as the fallback and for the conifer stand ratio.
- This touches terrain-micro, materials and apps/stw outside this layer, hence the ADR.

**Acceptance:**
- Frames 5000, 5200, 5300 with `--micro`, `--micro --materials analytic` and `--materials analytic`: no triangle lattice, no seam (gallery 972, 973).
  - Pixels shaded relative to the mesh face normal where terrain drew: 0 (was every detail pixel).
  - Band-pass (2 to 6 px DoG) energy on the block region at 5300 `--micro`: 6.50 to 4.50.
- Orbit (frame 600) unchanged. Frames 3000 and 4500 show fainter cluster-edge fringes (gallery 974).
- **Cost:** L40S, 1080p, frames 3400 to 5300, A/B interleaved x3, exclusive lock, 2,475 to 2,520 MHz.
  - Frame: +0.013 ms p50 and p99 plain (1.472 to 1.485 ms p50).
  - With `--micro --materials analytic`: +0.029 ms p50 and +0.024 ms p99.
  - This is outside the noise (all 3 pairs agree) but 0.13% of the 10 ms gate. 4070 SUPER not measured.
- **Determinism and tests:** `bench full --path dive-orbit-to-summit`: pose ok, leaves and drawn repeat true. `bench det` passes. Clippy is clean, and 37 tests pass in the four crates.

**Not done (rule 9 still open at 2 cm):**
- The blocks are still planar faces with one flat colour each (terrain-micro-0005).
- At 2 cm, terrain's own shade is a smooth magnified field with no millimetre detail.
- A block's top follows terrain's normal under it, where a rigid block should not (terrain-micro open question 4).
