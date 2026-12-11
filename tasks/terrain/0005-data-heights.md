---
id: terrain-0005
layer: terrain
title: Heights from the data pipeline's pyramid, checked against lidar
status: review
owner: claude-agent-terrain
branch: terrain/0002-0005-real-wasatch
claimed_at: 2026-12-10
depends: [terrain-0002, spikes-s4]
metric: terrain/lidar_rmse_m
---

## Goal

Sample the pipeline's cube-sphere height pyramid (start with the spike S4 tiles) into clusters at data levels, with relative heights and a C1 interpolant.

## Context

Spec: [layers/terrain/README.md](../../layers/terrain/README.md). (How heights are produced, point 2; Inputs). The real input is the pipeline's cell-aligned, area-weighted-mean pages, but `data-pipeline-0001` (its spec) is deferred, so this task depends on spike S4's tiles and a local conversion of them is acceptable.

## Acceptance criteria

- `terrain/lidar_rmse_m`: RMSE <= 0.15 m and abs(bias) <= 0.05 m against held-out lidar checkpoints in the valley, surface at data level.
- Data pages paged in at 447 m/s without holes (ancestor fallback counted).
- Datum chain documented end to end (NAVD88 and GEOID to ellipsoidal heights).

## Notes

A bias near 1 m usually means a NAD83 vs ITRF or geoid mistake (research 03 section 5).
