---
id: atmosphere-0007
layer: atmosphere
title: "Sun radiance at a point and SH9 sky irradiance for lighting-gi"
status: claimed
owner: claude-agent-sky4
branch: atmosphere/0007-0005-irradiance-aerial
claimed_at: 2026-12-11
depends: [atmosphere-0004]
metric: atmosphere.ground_irradiance_err
---

## Goal

Publish `sun_radiance`, `sky_irradiance(normal)` and `atmosphere.sky_sh9` so `lighting-gi` and `clouds` can light surfaces without re-implementing scattering.

## Context

Spec Outputs. Reference: libRadtran `edir` and `edn` from atmosphere-0002.

## Acceptance criteria

- `atmosphere.ground_irradiance_err` <= 5% for sun at 15, 30, 60 deg.
- SH9 update costs <= 0.02 ms per frame (part of `atmosphere.sky`).
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
