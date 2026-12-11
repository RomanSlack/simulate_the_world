---
id: spikes-s13
layer: spikes
title: "S13: a mountain meadow from 10 km to one blade, consistent appearance, within budget"
status: claimed
owner: claude-agent-s13
branch: worktree-agent-a885fe4508b617156
claimed_at: 2026-12-10
depends: [spikes-s8]
metric: grass GPU ms p99 along a 10 km to 0.1 m approach; per-distance appearance error vs brute-force reference; pop metric (S7); shimmer
---

## Question

Billions of grass blades: explicit blades near the camera, then clumps, then an aggregate surface (prefiltered BRDF with view-dependent hotspot and sheen, wind response) far away, handing off at the S8 blade at the near end. Can the whole chain stay within budget with no visible handoffs, correct shadows and translucency, and wind animation that stays coherent across levels?

## Acceptance

Same structure as S12: prefiltered levels, brute-force reference per distance band, GPU timing under exclusive lock with clock verification, appearance error and popping per band, both observers.
