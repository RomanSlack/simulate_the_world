---
id: clouds-0010
layer: clouds
title: Baked density volume around the camera (cut clouds pass to budget)
status: claimed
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
