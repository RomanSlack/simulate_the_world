---
id: core-coords-0002
layer: core-coords
title: Crate skeleton: f64 ECEF, anchors, camera uniform, precision checker
status: claimed
owner: claude-agent-geo
branch: worktree-agent-a6bd2ba4c6d432636
claimed_at: 2026-12-10
depends: [core-coords-0001]
metric: core-coords/precision_px_max
---

## Goal

Create the `stw-core-coords` crate with `Ecef`, `Anchor`, `CameraState`, `rel()`, `view_proj_rte()` and `precision::check()`, by porting the S0 scheme out of the spike, and turn the S0 camera path into the bench scene `coords-decades`.

## Context

Spec: [layers/core-coords/README.md](../../layers/core-coords/README.md). Prior result: [spikes/s0-first-light/README.md](../../spikes/s0-first-light/README.md) (worst error 6.0e-4 px over 13 decades, one anchor).

## Acceptance criteria

- `precision::check()` compares f64 truth with the GPU result read back from a render target (not only a CPU emulation of f32), and reports max and p99 error in px.
- `coords-decades` reproduces S0's sweep (10^7 m to 10^-5 m) through the crate API, headless, and appends one JSON line to the scorecard.
- `core-coords/precision_px_max` <= 0.01 px on that scene, measured on the reference GPU.
- Unit tests for `rel()` at Earth radius, at 10^8 m (geostationary range), and at 10^-5 m offsets.
- No em-dashes.

## Notes

Read the S0 source first; most of the math exists. Note in the result whether the GPU readback differs from the CPU f32 emulation (S0 caveat: FMA).
