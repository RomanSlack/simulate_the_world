---
id: flight-camera-0006
layer: flight-camera
title: "Continuity across the B4 to B5 hero-frame switch"
status: deferred
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [flight-camera-0002, core-coords-0001]
metric: flight.frame_switch_jump_px
---

## Goal

Re-express the camera pose in the hero object's local frame when `core-coords` promotes it, with no visible jump.

## Context

Spec representation table, B4 handoff. Depends on `core-coords` defining hero frames; can be tested with a synthetic hero frame first.

## Acceptance criteria

- `flight.frame_switch_jump_px` <= 0.01 px worst on-screen jump of fixed world points across the switch (synthetic hero frame at 1 m).
- Switching back (B5 to B4) is equally continuous.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.

## Notes

Deferred until `core-coords` publishes its hero-frame contract (Phase 2).
