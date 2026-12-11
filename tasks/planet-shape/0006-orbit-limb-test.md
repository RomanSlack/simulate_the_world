---
id: planet-shape-0006
layer: planet-shape
title: Orbit limb test: rendered silhouette against the analytic ellipsoid
status: claimed
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [planet-shape-0004, core-coords-0002]
metric: planet-shape/limb_px_err
---

## Goal

Add the bench scene `planet-limb` and measure the rendered Earth silhouette from 10^7 m against the analytic WGS84 limb.

## Context

Spec: [layers/planet-shape/README.md](../../layers/planet-shape/README.md). (What reality looks like: flattening moves the limb by about 1.5 px at this distance, so a sphere fails).

## Acceptance criteria

- 8 headings including views of both poles on the limb; silhouette extracted at sub-pixel precision.
- `planet-shape/limb_px_err` <= 0.25 px.
- Negative control: a 6,371 km sphere fails the test.

## Notes

Terrain relief is under 0.83 px at this distance; render the bare ellipsoid for this test.
