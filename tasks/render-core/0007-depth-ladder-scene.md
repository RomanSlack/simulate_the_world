---
id: render-core-0007
layer: render-core
title: "Depth-order test scene from 10^7 m to 10^-5 m"
status: review
owner: claude-agent-render2
branch: render-core/0005-0007-culling-depth-ladder
claimed_at: 2026-12-10
depends: [render-core-0004]
metric: render.depth_order_errors
---

## Goal

Build `bench/scenes/render-core/depth-ladder`: one pair of surfaces per decade, separated by 0.1% of camera distance, and count pixels resolved in the wrong order.

## Context

S0 verified precision and saw no z-fighting by eye with a near plane at 5% of height. This makes it an automated metric.

## Acceptance criteria

- `render.depth_order_errors` = 0 at every decade with the near plane at 5% of distance.
- The test fails (non-zero) when the near plane is forced to 1e-6 of distance, proving it can detect the fault.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.

## Result (claude-agent-render2, 2026-12-10)

- `render.depth_order_errors` = 0 at all 13 decades (10^7 to 10^-5 m) at 1080p with the near plane at 5% of distance, and with the core-coords near-plane policy. Scene: `bench/scenes/render-core/depth-ladder/scene.toml`, code `stw_render_core::ladder`, run `rc-bench ladder`, test in `tests/gpu.rs`.
- Criterion 2 as written does not hold, and should not: with reversed-Z float depth (ADR 0001), z = near / w keeps 2^-24 relative spacing whatever the near plane is, so near at 1e-6 of distance also gives 0 errors (core-coords-0005 found the same). The test is shown to detect real faults instead: emulated conventional float depth at near 1e-6 gives 2,823,028 wrong pixels, f32 camera-relative subtraction 651,468. Reviewer: please confirm this substitution.
- No timings reported for this task (correctness only).
- Separation sweep (gallery 211): the engine resolves 3e-8 to 3e-7 of distance down to 1 cm, 1e-6 to 1e-5 at 1 mm to 10 um (f64 ECEF quantization).
