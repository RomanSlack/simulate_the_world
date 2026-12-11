---
id: atmosphere-0003
layer: atmosphere
title: "Transmittance and multiple-scattering LUTs (Hillaire 2020)"
status: review
owner: claude-agent-atmo
branch: worktree-agent-add12fdd503a6501e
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

## Results (claude-agent-atmo, 2026-12-10)

- Crate `layers/atmosphere` (`stw-atmosphere`): `AtmosphereParams` (adds `bottom_radius_m` and `ground_altitude_m`, renames the top to `top_altitude_m`), `transmittance()` CPU integrator, pass `atmosphere.lut` implementing render-core's `Pass` (imported shared resources `atmosphere.transmittance_lut` and `atmosphere.multiscatter_lut`).
- **`atmosphere.transmittance_err`:** 0.41% max, 0.055% p99 (`natural_present_slc`); 0.17% max (Hillaire constants). 1,000 pairs, seed 20261210, RTX 4070 SUPER. This needed a spec change: 512 x 128 `Rgba32Float` holding ln(optical depth) instead of 256 x 64 `Rgba16Float` holding T (which gave a 100% max error), and a mapping written in heights to avoid f32 cancellation. Steps in `layers/atmosphere/experiments.jsonl`.
- **Multiple-scattering LUT:** GPU matches the CPU build to 0.08% of peak.
- **Skip:** dispatches per frame [2, 0, 0, 0, 2, 0] for (first frame, unchanged x3, params changed, unchanged), checked by test. Skipped frames measured 0 dispatches, 0.0007 ms (timer floor).
- **Recompute time: 0.054 ms p50, 0.057 ms p99, which fails the 0.05 ms gate by 9%.** Measured through `tools/gpu-lock` with a 1 ms busy pass every frame; nvidia-smi showed P0 for the whole run, 2,730 MHz median. Simpson 200 instead of trapezoid 500, plus interval counts scaled to path length, brought it down from 0.106 ms. It is now latency-bound (long grazing rays, the drain between the two dispatches). Next: split the integral at the ozone tent kinks so long rays need about 100 intervals, or quantise nadir-sphere updates so recomputes are rare. The second matters more: `ground_altitude_m` is a parameter, so a moving camera triggers recomputes.
- **Against libRadtran** (CPU sky integrator through the GPU LUTs, `tools/reference/compare.py`): sky luminance RMSE 10.5%, 0.008 u'v' (sun 5 to 60 deg); direct beam within 2.1% per channel at sun 15 deg and above; ground irradiance 0.2 to 5.4%; twilight 37%; limb 5.3% below 32 km, but 2 to 2.5x too bright above 36 km (single-exponential Rayleigh). Gallery 180 to 182.
