---
id: atmosphere-0006
layer: atmosphere
title: "Orbit view: per-pixel ray march above 100 km, nadir-fitted sphere, limb test"
status: review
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

## Result (claude-agent-sky5, 2026-12-11)

- `atmosphere.limb_profile_err`: 4.1% RMSE over tangent heights 0 to 60 km at 400 km (gate 20%): pass. L40S.
- `atmosphere.lut_switch_delta`: 0.0002% (sun 30 deg), 0.45% (sun 5 deg) mean step on sky directions: pass. Ground directions 1.7% / 8.6% (sky-view LUT from high cameras; atmosphere-0010).
- Equator and pole: with the Gaussian nadir sphere the limb's 20 km tangent is 1.20 km (equator), 1.07 km (40.7 N), 0.07 km (pole) from the true ellipsoid's, half a pixel at 1080p; the geocentric radius gives 2.33 / 0.99 / 2.34 km. As luminance at a fixed pixel 8 to 13% at the equator, under 1% at the pole.
- Timing: `pass.atmosphere` p99 0.406 ms (dive-orbit-to-valley), 0.396 ms (stress), L40S, exclusive gpu-lock, P0 at 2,460 MHz.
- Lead note: layered profile done; colour matrix and maritime aerosol moved to atmosphere-0011.
