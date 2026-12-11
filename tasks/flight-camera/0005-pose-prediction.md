---
id: flight-camera-0005
layer: flight-camera
title: "Predicted poses for streaming prefetch"
status: review
owner: claude-agent-coords3
branch: core-coords/0004-camera-cell-stress-path
claimed_at: 2026-12-10
depends: [flight-camera-0003]
metric: flight.predict_err_rel
---

## Goal

Implement `CameraPrediction::predict(frames_ahead)`: exact in playback, constant-velocity-in-log-distance in interactive mode.

## Context

Research 02 risk 2 (generation at speed) names predictive prefetch along the flight path as a mitigation. `streaming` consumes this.

## Acceptance criteria

- `flight.predict_err_rel` <= 1% of d at +20 frames on `dive-orbit-to-valley` replayed as interactive input.
- Prediction costs <= 0.01 ms per call.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
