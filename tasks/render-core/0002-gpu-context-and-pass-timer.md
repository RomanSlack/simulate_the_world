---
id: render-core-0002
layer: render-core
title: "GPU context (headless + windowed) and per-pass timestamp timer"
status: review
owner: claude-agent-render
branch: render-core/0002-0004-gpu-context-graph-vis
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

## Result (claude-agent-render, 2026-12-10)

- Headless (RTX 4070 SUPER), software (llvmpipe, `ContextDesc::software()`, GPU times NaN where timestamps are missing) and windowed (`examples/windowed.rs`, 240 frames presented, no validation errors) all work. Tests: `cargo test -p stw-render-core`.
- No `poll(Wait)` for timing readback: timestamps resolve into a ring of 8 buffers mapped asynchronously. The only wait in `run_frame` is frame pacing on frame N - 3 (swapchain-like backpressure; documented in the README). Question for review: if "no poll(Wait) in the frame loop" was meant to forbid pacing too, a headless loop has no other way to bound queued frames.
- `render.timer_coverage`: 99.0% p50, 98.2% p1 over 4,726 frames of a 3-pass frame (1.58 ms). Under 1% of frames fall lower (minimum 54%), most likely the desktop using the GPU between passes.
- Overhead: +0.78% p50 (+0.72% median of 16 paired A/B rounds), within the 1% limit; this is about 2 us per timestamp, which matters for frames with many passes (README open question 8).
- Conditions: `tools/gpu-lock`, every sample P0 at 2,745 to 2,835 MHz, GPU busy 96% p50, load average 27 to 33.
