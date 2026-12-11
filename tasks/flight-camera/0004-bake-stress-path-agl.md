---
id: flight-camera-0004
layer: flight-camera
title: "Bake stress-1000mph-100m heights from the DEM"
status: review
owner: claude-agent-coords3
branch: core-coords/0004-camera-cell-stress-path
claimed_at: 2026-12-10
depends: [flight-camera-0002, spikes-s4]
metric: flight.stress_v_over_d_err
---

## Goal

Write the offline baker (Python, in `pipeline/` or `bench/tools/`) that turns the stress segment's 100 m AGL track into ellipsoidal heights from Copernicus GLO-30 plus geoid, and check the provisional start point.

## Context

Spec stress path table. Start 40.700 N 111.960 W heading south, 4.47 km, terrain expected 1,280 to 1,400 m (provisional). Needs the S4 data round trip (DEM on `/data/stw`).

## Acceptance criteria

- Terrain along the track checked; if outside 1,280 to 1,400 m, the start point is moved and the spec updated.
- Baked path: measured AGL on the engine's terrain within 100 +/- 10 m and v/d within 4.47 /s +/- 2% (`flight.stress_v_over_d_err`).
- Baker is deterministic (same DEM bytes, same path file bytes).
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
