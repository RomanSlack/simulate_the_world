---
id: clouds-0010
layer: clouds
title: Baked density volume around the camera (cut clouds pass to budget)
status: review
owner: claude-agent-clouds4
branch: clouds/0010-baked-density
claimed_at: 2026-12-11
depends: [clouds-0006]
metric: pass.clouds p99 on dive-orbit-to-valley (above 1 km <= 1.5 ms, at or below 1 km <= 0.6 ms)
---

## Goal

clouds-0006 runs at p99 3.61 ms above 1 km and 0.78 ms below on the L40S (budget 1.5 / 0.6), and the 4070 SUPER is about 2.6x slower on in-cloud segments. 55% of the worst frames is the near segment, and each density sample costs about 10x S9's because it evaluates 3 layers and up to 8 noise octaves. Bake the full density (coverage, type, noise) into a camera-centred 3D texture (clipmap), refreshed incrementally at a low rate, and march that instead.

## Acceptance

- pass.clouds p99 within budget on both Dive bands and the WGS84 stress path on the L40S, and measured once on the 4070 SUPER.
- clouds.temporal_err p95 <= 0.08; no NaN; deterministic hashes as in 0006.
- Baked vs direct density error reported (mean and max over 200,000 points).
- Also fix if cheap, else report: dotted fringe at cloud-terrain meeting (depth-aware upsample), vertical walls at snapshot cell edges, pixel-scale speckle at 400 km.
- Live engine stills along the whole Dive (apps/stw, after render-core wires 0006) show no regressions.

## Result (claude-agent-clouds4, 2026-12-11, to review)

| Criterion | Result |
|---|---|
| pass.clouds p99, L40S (`--quick`, every frame) | dive above / at or below 1 km **1.14 / 0.52** ms, `stress-1000mph-100m-glo30` **1.28 / 0.59**: pass (was 3.61 / 0.78 and 1.57 / 0.86) |
| pass.clouds p99, RTX 4070 SUPER (exclusive lock, nvidia-smi clocks 2,475 to 2,850 MHz, desktop in use) | dive **2.95 / 2.76**, stress **2.94 / 2.12**: fail (old configuration on the same run 8.97 / 2.85) |
| temporal_err p95 | **0.055** (cloud pixels 0.067); direct density same build 0.063: pass |
| NaN, determinism | 0 non-finite on every run; all 10 shots' clouds hashes identical over two runs (one composite colour hash, 829, differed through terrain page timing as in clouds-0006) |
| Baked vs direct, 200,000 points | mean 0.046 / 0.072 / 0.52% of max extinction (Twin Peaks / above the deck / in cloud), max 21 / 46 / 59% at single cloud-edge points |
| Dotted fringe | fixed (reconstruct merge-depth bug, gallery 881) |
| Vertical walls | not fixed: 2D coverage noise extruded per column (README Open question 12) |
| Orbit speckle at 400 km | gone inside the baked region, not outside it (coverage remap thresholding at footprint scale) |
| Live engine stills | gallery 882, `orbit_shots_check.py` passes all 8 |

`--clouds` stays off by default (over budget on the 4070 SUPER). The 4070's ground band is bound by the far march (1.70 ms; only `far_interleave` 4 halves it). Details in `layers/clouds/README.md` Log and `experiments.jsonl`.
