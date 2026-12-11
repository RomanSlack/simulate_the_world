---
id: bench-0003
layer: bench
title: "First golden paths: stress-1000mph-100m and dive-orbit-to-valley"
status: review
owner: claude-agent-bench
branch: bench/0002-0004-runner-paths-quick
claimed_at: 2026-12-10
depends: [flight-camera-0002]
metric: bench.determinism_pass
---

## Goal

Write `bench/paths/stress-1000mph-100m.path.toml` and `bench/paths/dive-orbit-to-valley.path.toml` exactly as defined in the flight-camera spec, and wire path playback into the runner with per-segment and per-band statistics.

## Context

Path definitions: [layers/flight-camera/README.md](../../layers/flight-camera/README.md). Stress AGL baking is flight-camera-0004; until then use procedural terrain and record `terrain_source`.

## Acceptance criteria

- Both paths play headless at fixed t = N / 100 s; segments `warm`, `approach`, `stress`, `exit` reported separately; warm excluded.
- Pose hash identical across two processes (`bench.determinism_pass` for poses).
- Per-band p99 reported for the Dive path using `CameraState.band`.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
