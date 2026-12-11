---
id: spikes-s14
layer: spikes
title: "S14: sagebrush steppe and Gambel oak scrub from 10 km to one leaf"
status: review
owner: claude-agent-s14
branch: worktree-agent-ac0b8459de5ca3bda
claimed_at: 2026-12-10
depends: []
metric: shrub GPU ms p99 along a 10 km to 0.3 m approach; per-distance appearance error vs brute force (ADR 0010 gates); pop metric
---

Most of the natural Salt Lake Valley floor and foothills is sagebrush steppe and Gambel oak/maple scrub, and no spike covers it (research 07). Build the two communities (big sagebrush with its grey-green, hairy, aromatic leaves; Gambel oak clonal thickets) from measured architecture and stand statistics, with the ADR 0010 LOD chain (R, C, T, J preserved per level), a brute-force reference per distance band, and GPU timing under exclusive gpu-lock with clock verification.
