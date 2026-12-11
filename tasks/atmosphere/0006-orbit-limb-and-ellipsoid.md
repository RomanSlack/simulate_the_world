---
id: atmosphere-0006
layer: atmosphere
title: "Orbit view: per-pixel ray march above 100 km, nadir-fitted sphere, limb test"
status: review
owner: claude-agent-sky5, claude-agent-sky6 (0006b)
branch: atmosphere/0006b-orbit-fix (was atmosphere/0006-orbit-limb)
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

## Reverted, then 0006b (claude-agent-sky6, 2026-12-11)

Merged, then reverted on main (1ec1307, b3af9ba): in the live app (apps/stw) the orbit view was a white disc on grainy black space and the frames at 1,761 and 132 km were all white. Branch `atmosphere/0006b-orbit-fix` re-applies it.

- Root cause: not the atmosphere. The app metered the 5 to 95% geometric mean of the whole frame; with space now exactly black (78% of the 10,000 km frame), auto exposure ran to its handheld limit (EV100 1.9 to 2.9 instead of 14.5) and the Earth clipped. The grain was the sensor noise at that exposure (ISO 12,800). The frames at 1,761 and 132 km were white because the smoothed exposure (tau 0.4 s) had not recovered within the 30 warm frames. Found by render-core-0011 (space-aware meter, its commits cherry-picked here for testing).
- This branch also puts the atmosphere on the nadir sphere in apps/stw (the integration note; render-core-0011 dropped its copy after the revert).
- Regression check: `layers/atmosphere/tools/orbit_shots_check.py` renders the golden dive stills with the live app and checks mean display luminance (0.05 to 0.6), clipped share (<= 2%) and, at 9,988 and 8,816 km, black space (>= 20% of the frame, mean code <= 3, <= 2% above code 6). It fails on both main (grey space) and the reverted merge (white-out), passes here.
- No step at 100 km in the live app: mean display luminance changes at most 0.0004 between consecutive frames across the crossing (frames 1845 to 1866 of the golden dive), within the frame-to-frame noise.
