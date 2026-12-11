---
id: planet-shape-0002
layer: planet-shape
title: WGS84 ellipsoid and geodetic conversions in f64
status: claimed
owner: claude-agent-geo
branch: worktree-agent-a6bd2ba4c6d432636
claimed_at: 2026-12-10
depends: [planet-shape-0001, core-coords-0002]
metric: planet-shape/geodetic_roundtrip_err_m
---

## Goal

Implement `WGS84`, `geodetic_to_ecef`, `ecef_to_geodetic` and `enu_basis` in f64, verified against GeographicLib.

## Context

Spec: [layers/planet-shape/README.md](../../layers/planet-shape/README.md)..

## Acceptance criteria

- 10^6 random points, heights from -11 km to 10^7 m, including both poles and the antimeridian.
- `planet-shape/geodetic_roundtrip_err_m` <= 1 µm and agreement with GeographicLib within 1 µm.
- Benchmark: ns per conversion on the reference CPU recorded.

## Notes

Use a non-iterative or bounded-iteration inverse (for example Vermeille 2011); document the choice.
