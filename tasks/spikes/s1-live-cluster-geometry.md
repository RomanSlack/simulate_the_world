---
id: spikes-s1
layer: spikes
title: "S1: runtime-generated geometry into a cluster (Nanite-style) pipeline"
status: done
owner: claude-lead
branch: main
claimed_at: 2026-12-10
depends: [spikes-s0]
metric: GPU ms to generate + cluster + build hierarchy for one frame's new nodes
---

## Question

Nanite-style rendering builds cluster hierarchies offline. Our geometry is generated live. Can we generate terrain and grass geometry on the GPU and produce renderable clusters with a LOD hierarchy within about 1.5 ms per frame on the RTX 4070 SUPER at Dive-like churn (camera at 100 m altitude moving 447 m/s)?

## Acceptance

- Measured GPU ms for generation + clustering + hierarchy, per frame, at the stress case.
- Comparison against at least one fallback (cluster-native generation, or per-node simplified meshes).
- A recommendation for the rendering core, recorded in the journal and as an ADR draft.
