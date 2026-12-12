---
id: terrain-micro-0003
layer: terrain-micro
title: Prefiltered sub-pixel grains (pass the pop gate and reach 1.5 ms)
status: review
owner: claude-agent-micro2
branch: terrain-micro/0003-prefiltered-grains
claimed_at: 2026-12-11
depends: [terrain-micro-0002]
metric: dive/pop_max_resolved and pass.terrain_micro p99
---

## Goal

terrain-micro-0002 put S10's talus on the real terrain with no swap, but measured (L40S, 1920x1080, `dive-orbit-to-summit`): pop gate p99 1.28e-2 (target 1e-4) and `pass.terrain_micro` p99 4.72 ms below 10 m (target 1.5 ms). Both have the same root: grains of 1 to 4 px are drawn as marched geometry. Their growing edges flip single jitter samples (10 to 40 luma levels each) all over the fine-gravel area, and they are most of the march's work.

## Approach (first try)

1. Draw an octave as geometry only from about 4 px (its weight reaches 1 at 8 px, say). Below that, the octave contributes statistics only: its share of top albedo (mean colour mix by cover), its normal variance (a LEAN or Toksvig-style roughness term on the shading normal) and its mean self-shadowing (S10's K factors), all tabulated per footprint from the CPU twin like the existing mean tables.
2. Hand off geometry to statistics with matched means (the existing tables) and matched variance, so the resolved pixel changes by under 2 levels per frame.
3. Measure with `terrain-micro-harness pop` and `timing` exactly as in the layer README Metrics, plus stills against 0002's.

## Acceptance criteria

- Pop gate p99 over frames 3400-5300 (every 20) at or under 1e-4, or the measured value and an ADR 0010 amendment proposal for continuous morphs if the remaining changes are motion-sized.
- `pass.terrain_micro` p99 below 10 m at or under 1.5 ms on the L40S (clocks verified), or the measured value with the next step.
- Rendered 16x16 block mean bias (consistency mode) at D over 10 m under 2 levels.
- Stills at the 0002 frames, labelled standalone pass harness.

## Notes

- Other open items from 0002, not in scope here: ADR 0009 (3D planet-fixed lattice instead of the 0.25 deg tangent-plane regions), per-place recipes from `soil`, terrain's refinement octaves under the grains (layer README, Open questions).

## Result (claude-agent-micro2, 2026-12-11)

- Pop gate: **p99 9.6e-7, max 9.6e-7** (95 frames, 3400-5300 every 20, K=8, L40S). Met.
- `pass.terrain_micro` p99 below 10 m: **4.95 ms on the L40S, 12.0 ms on the RTX 4070 SUPER**. Not met. Next step: per-cell analytic marching, then half-resolution marching; otherwise an ADR 0017 ground-detail line (layer README open question 7).
- Block mean bias over 10 m: **+1.96 at 56 m (met), +6.89 at 12 m (not met)**. Cause: area-mean tables at grazing views. Next step: view-binned tables (open question 6).
- Stills at the 0002 frames: `gallery/2026-12-11/890` and `891` (standalone pass harness); live engine `892` and `893` (local video).
- App: `stw --micro` (off by default, over budget).
