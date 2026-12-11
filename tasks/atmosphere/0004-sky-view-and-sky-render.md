---
id: atmosphere-0004
layer: atmosphere
title: "Sky-view LUT and sky rendering, checked against libRadtran"
status: claimed
owner: claude-agent-sky3
branch: atmosphere/0004-sky-view
claimed_at: 2026-12-11
depends: [atmosphere-0002, atmosphere-0003]
metric: atmosphere.sky_radiance_rmse
---

## Goal

Implement the per-frame sky-view LUT and sky pixels in `atmosphere.composite`, and the `sky-dome-slc` bench scene that compares rendered radiance with the reference tables.

## Context

Spec metrics. Also run Bruneton 2017 spectral vs 3-wavelength once to report how much of the error is RGB alone (open question 2).

## Acceptance criteria

- `atmosphere.sky_radiance_rmse` luminance <= 10% and Delta u'v' <= 0.01 for sun >= 5 deg.
- `atmosphere.twilight_radiance_rmse` measured and reported (target 25%, provisional).
- RGB-only error from Bruneton's spectral comparison reported in the layer log.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
