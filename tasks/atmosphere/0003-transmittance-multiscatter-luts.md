---
id: atmosphere-0003
layer: atmosphere
title: "Transmittance and multiple-scattering LUTs (Hillaire 2020)"
status: claimed
owner: claude-agent-atmo
branch:
claimed_at: 2026-12-10
depends: [atmosphere-0001]  # render-core-0003 integration deferred: build LUT passes standalone, register in the frame graph when it lands
metric: atmosphere.transmittance_err
---

## Goal

Implement `AtmosphereParams`, the CPU `transmittance` integrator, and the `atmosphere.lut` pass producing the 256x64 transmittance and 32x32 multiple-scattering LUTs.

## Context

Spec Outputs and Hillaire 2020; constants from Bruneton 2017.

## Acceptance criteria

- `atmosphere.transmittance_err` max relative error <= 0.5% over 1,000 random (height, direction) pairs vs the CPU integrator with 10,000 steps.
- Pass skipped on frames where params are unchanged (0 ms); <= 0.05 ms when recomputed.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
