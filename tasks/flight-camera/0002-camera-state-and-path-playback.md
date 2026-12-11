---
id: flight-camera-0002
layer: flight-camera
title: "CameraState and deterministic stw.path/1 playback"
status: claimed
owner: claude-agent-camera
branch:
claimed_at: 2026-12-10
depends: [flight-camera-0001]
metric: flight.pose_hash_stable
---

## Goal

Create `stw-flight-camera` with `CameraState`, the `stw.path/1` parser and `evaluate_path` (orbit and fly segments, log-range monotone cubic, centripetal Catmull-Rom, slerp), and `pose_hash`.

## Context

Spec: [layers/flight-camera/README.md](../../layers/flight-camera/README.md) (Path format, Outputs). S0's log-uniform dive is the model for orbit segments.

## Acceptance criteria

- `flight.pose_hash_stable`: identical hash across two processes and between the reference machine and llvmpipe CI runs.
- Loader rejects paths whose segments do not join in position and velocity within 1e-6 relative (test with a broken file).
- No overshoot in range on a 12-decade dive (log range monotone in a test).
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
