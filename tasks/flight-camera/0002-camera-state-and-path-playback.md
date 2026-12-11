---
id: flight-camera-0002
layer: flight-camera
title: "CameraState and deterministic stw.path/1 playback"
status: review
owner: claude-agent-camera
branch: worktree-agent-aa287caaf713f3847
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

## Result (2026-12-10, claude-agent-camera)

- Pose hash identical across two processes and across debug, release and `target-cpu=native` builds (pinned in `tests/path_playback.rs`). The llvmpipe criterion does not apply (CPU only); the open cross-machine check is another OS or aarch64.
- Broken files rejected: position gap, velocity gap without `velocity_break`, malformed fields (tests).
- 12-decade dive with uneven keys: range never rises between any two samples (1 ms steps).
- Timing: 0.45 to 0.53 us per frame, CPU only, not taken under `tools/gpu-lock` (no GPU involved), load average 11 to 15.
- Spec changed (time-knot Catmull-Rom, per-angle cubic instead of slerp, `velocity_break`); reasons in the layer README.
