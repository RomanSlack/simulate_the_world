---
id: render-core-0007
layer: render-core
title: "Depth-order test scene from 10^7 m to 10^-5 m"
status: claimed
owner: claude-agent-render2
branch:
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
