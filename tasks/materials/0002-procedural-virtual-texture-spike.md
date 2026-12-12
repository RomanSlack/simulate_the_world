---
id: materials-0002
layer: materials
title: Spike - procedural virtual texture cache for surface detail (ADR 0018)
status: claimed
owner: claude-agent-materials1
branch: materials/0002-pvt-spike
claimed_at: 2026-12-11
depends: [materials-0001]
metric: surface detail cost on the 4070 SUPER (lookup + bake per frame) and pop gate while the cache fills
---

## Goal

Prove or kill ADR 0018 on the live Dive: bake procedural rock and soil detail (albedo, normal, roughness; planet-fixed, prefiltered, mean-preserving) into a GPU page cache driven by a feedback pass, and shade terrain and terrain-micro rocks from it in `apps/stw`.

## Acceptance

- Rocks and ground below 100 m no longer read as flat colour (live-engine stills and a descent recording; owner judges).
- Lookup p99 and bake p99 per frame on the 4070 SUPER and L40S; target 0.5 + 0.3 ms.
- Pop gate under 1e-4 on dive-orbit-to-summit and the stress path while pages arrive (coarser mip has the same mean).
- Page content hash identical across runs and machines (determinism).
- Recommendation: accept, change, or reject ADR 0018, with numbers.
