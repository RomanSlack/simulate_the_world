---
id: atmosphere-0006
layer: atmosphere
title: "Orbit view: per-pixel ray march above 100 km, nadir-fitted sphere, limb test"
status: claimed
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [atmosphere-0002, atmosphere-0005]
metric: atmosphere.limb_profile_err
---

## Goal

Render the atmosphere from space (B0) with the per-frame nadir-fitted sphere and measure the limb against MYSTIC.

## Context

Spec representation (planet shape note) and open question 3: a sphere is exact near the camera and up to 21 km off at the far limb.

## Acceptance criteria

- `atmosphere.limb_profile_err` <= 20% RMSE at 400 km over 40.7 N.
- `atmosphere.lut_switch_delta` <= 1% mean radiance step when the Dive crosses 100 km.
- Report the limb error at equator and pole views to answer whether the ellipsoid matters.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.

## Lead note (2026-12-11)

Approved by the lead: replace the single-exponential profiles with a layered density profile in the contract, aerosol first (high-altitude aerosol lights the twilight glow; libRadtran profiles take twilight from 19.5% to about 10%). Also re-measure the 3x3 colour matrix on the final model, and consider maritime aerosol over the sea.
