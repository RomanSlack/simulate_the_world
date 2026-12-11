---
id: planet-shape-0004
layer: planet-shape
title: Cancellation-free GPU vertex offsets on the curved ellipsoid
status: review
owner: claude-agent-geo2
branch: worktree-agent-a75c495ce70e7afd3
claimed_at: 2026-12-10
depends: [planet-shape-0003]
metric: planet-shape/gpu_offset_err_px
---

## Goal

Implement the shader function `rel_offset` that places a vertex relative to an anchor on the ellipsoid from integer offsets and relative heights, without ever forming an absolute ECEF position in f32.

## Context

Spec: [layers/planet-shape/README.md](../../layers/planet-shape/README.md). (Mapping point 3). S0 computed offsets on the CPU on a sphere; S1 was flat; this is the step neither spike tested.

## Acceptance criteria

- Error against f64 truth for every node level 0 to 29, offsets up to the node size and up to 2^24 finest units, heights from -11 km to +9 km.
- `planet-shape/gpu_offset_err_px` <= 0.01 px at the distance each node would be drawn (4 px target), and the relative error reported as a function of offset size.
- A negative control: the naive formula (absolute f32 positions subtracted) shows the expected failure.
- Includes nodes straddling each of the 12 face edges.

## Notes

If the closed-form difference of the ellipsoid factor is awkward, a short series expansion is fine; state its error bound.
