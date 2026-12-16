---
id: camera-optics-0008
layer: camera-optics
title: Wire the observer into the Dive frame, pre_exposure feedback, timing at the worst point
status: open
owner:
branch:
claimed_at:
depends: [camera-optics-0002, render-core-0005, bench-0003]
metric: pass.camera_optics
---

## Goal

Run the observer passes in the real frame (after TAAU), feed `pre_exposure` into `frame.uniforms` with the non-blocking histogram ring, and measure `pass.camera_optics` on `dive-orbit-to-grass` and `stress-1000mph-100m`.

## Context

- README Budgets: 0.4 ms of the 0.7 ms post line.
- The demo slice measured the passes on a sky-only frame (README Log); a real frame changes nothing in the per-pixel cost but adds TAAU ordering and the B0 metering question (open question 7).
- Propose the `camera_optics.*` lines for `bench/budgets.toml` (protected: through the bench owner).

## Acceptance criteria

- `pass.camera_optics` p99 <= 0.4 ms on both paths under `tools/gpu-lock`, every sample at P0 full clock.
- No frame waits on the histogram readback (CPU record time unchanged within noise).
- Maturity M2 once the observer runs inside The Dive.
