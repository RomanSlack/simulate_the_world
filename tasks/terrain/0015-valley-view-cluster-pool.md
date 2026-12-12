---
id: terrain-0015
layer: terrain
title: Valley View cluster pool thrash (about 200 evictions and regenerations every frame)
status: open
owner:
branch:
claimed_at:
depends: [terrain-0014]
metric: terrain_residency p50 on valley-walk (bench full, engine cpu_detail) and drawn-hash repeat on valley-walk
---

## Goal

At the Valley View (`valley-walk`, 1.7 m eye height, +-60 degree pans) the cluster pool (131,072 slots, `apps/stw/src/engine.rs`) is full. terrain-0014's per-section timers (removed again) measured, per frame: about 200 clusters evicted and about 200 regenerated (p50 197 / 199, p90 361 / 365), and the GPU's cluster request list full (8,192 distinct requests on every readback, overflow). Sorting that list costs about 0.7 ms and the jobs about 0.3 ms: the terrain residency p50 is 1.1 ms against the README's 0.2 ms CPU target. It also means the view never settles: some visible nodes are always drawn by a coarser ancestor (the drawn-cluster hash never repeats on valley-walk).

## Context

- `EVICT_AGE` is 30 frames and eviction starts when fewer than `FREE_LOW` (16,384) slots are free; a pan of 60 degrees and back takes longer than 30 frames, so clusters just off screen are evicted and regenerated.
- How many clusters does the Valley View need? Count the desired leaves plus the resident ancestors at the standpoint (`Engine::read_selection`) and compare with the pool.

## Acceptance

- terrain_residency p50 <= 0.3 ms and p99 <= 2 ms on `valley-walk` (exclusive `bench full`, load <= 8), VRAM stays within the README's 384 MB terrain budget (or an ADR).
- Drawn-cluster hash repeats on valley-walk, or the reason it cannot is written down.

## Notes

Options: count the clusters the view needs first; then either a larger pool (12-byte vertices x 81 x slots), a longer eviction age or an LRU by screen importance instead of a fixed age, or a cheaper request path (filter requests already resident before sorting; GPU-side compaction).
