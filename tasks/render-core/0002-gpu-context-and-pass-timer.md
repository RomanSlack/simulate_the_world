---
id: render-core-0002
layer: render-core
title: "GPU context (headless + windowed) and per-pass timestamp timer"
status: claimed
owner: claude-agent-render
branch:
claimed_at: 2026-12-10
depends: [render-core-0001]
metric: render.timer_coverage
---

## Goal

Create the `stw-render-core` crate with `GpuContext` (required feature set from the spec) and a minimal per-pass GPU timer that delivers `FrameTimings` two frames late without waiting in the loop.

## Context

Spec: [layers/render-core/README.md](../../layers/render-core/README.md) (Outputs: device and features, timings). S0 has working timestamp code; S2 lists the features this driver reports. Research 01 notes a wgpu-31-compatible wgpu-profiler is unverified, so write our own (about 100 lines).

## Acceptance criteria

- Headless and windowed device creation both work on the reference machine; headless also on llvmpipe (correctness only).
- `FrameTimings` records per pass and frame totals; no `poll(Wait)` in the frame loop.
- `render.timer_coverage` (sum of pass times over GPU frame time) between 95% and 100% on a 3-pass test frame.
- Timer overhead measured: GPU frame time with and without timestamps differs by at most 1% (GPU kept busy).
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
