---
id: trees-conifer-0005
layer: trees-conifer
title: LOD chain on the GPU: crown proxy, cluster DAG with spray volumes, shoot volumes, needles
status: open
owner:
branch:
claimed_at:
depends: [trees-conifer-0004, render-core-0005]
metric: perf/trees_conifer_ms_p99; trees-conifer/lod_luma_step
---

## Goal

Render the archetype library from 10 km to 1 m inside 1.0 ms p99 on the reference machine with no visible band transitions ([README](../../layers/trees-conifer/README.md), "Representation per scale band").

## Acceptance criteria

- `perf/trees_conifer_ms_p99` <= 1.0 ms on `stress-1000mph-100m` over closed spruce-fir forest, exclusive `tools/gpu-lock`, clock verified (AGENTS.md).
- `lod_luma_step` <= 0.5 levels at every switch (S7 method); gap fraction within 0.03 across representations.
- Gallery: zoom contact sheet from 10 km to 1 m over one stand.
- No em-dashes.

## Split (2026-12-11)

trees-conifer-0020 draws near conifers through trees-broadleaf's three mesh LODs inside 1 km. This task keeps the full GPU LOD chain (crown proxy, cluster DAG, spray and shoot volumes, needles) from 10 km to 1 m.
