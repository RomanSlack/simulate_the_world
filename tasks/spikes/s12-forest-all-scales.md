---
id: spikes-s12
layer: spikes
title: "S12: millions of conifers from 16 km to one needle, consistent appearance, within budget"
status: claimed
owner: claude-agent-s12
branch: (agent worktree)
claimed_at: 2026-12-10
depends: [spikes-s5]
metric: forest GPU ms p99 along a 16 km to 0.3 m approach; per-distance appearance error (luminance, colour, gap fraction) vs brute-force reference; pop metric (S7)
---

## Question

A Wasatch conifer forest is millions of trees in view from 16 km (10 miles) and a single tree with needles up close. Can one LOD chain (full geometry, simplified geometry, impostors or volumetric/aggregate canopy, and a far-field reflectance on the terrain) render it within budget, with the forest's brightness, colour, texture, gaps, and self-shadowing identical across every transition, under sun at several angles, through both the camera and eye observers?

## Acceptance

- Trees from S5/S5b growth (or recipe variants seeded by ObjectKey), placed at measured stand densities.
- Every LOD level derived from the level below by prefiltering, never hand-tuned; ground truth = brute-force render of full geometry (many samples, offline) at the same view.
- Shadows and canopy self-shadowing correct at all distances (statistical shadowing at far LODs, matched to the near-field).
- Metrics: GPU ms p99 under exclusive gpu-lock with clock verification; appearance error per distance band vs reference; popping per S7's definition.
