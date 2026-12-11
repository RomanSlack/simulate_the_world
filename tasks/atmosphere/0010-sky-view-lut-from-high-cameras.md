---
id: atmosphere-0010
layer: atmosphere
title: "Sky-view LUT accuracy for cameras high in the atmosphere (ground directions 1.7 to 8% low at 100 km)"
status: open
owner:
branch:
claimed_at:
depends: [atmosphere-0006]
metric: atmosphere.lut_switch_delta
---

## Goal

Make the sky-view LUT agree with the per-pixel march for downward directions when the camera is high (40 to 100 km), so SH9 sky irradiance and any LUT reader see the same ground radiance as the orbit march.

## Context

atmosphere-0006 measured the step at the 100 km switch (`tests/orbit.rs` `lut_switch_delta`): sky directions step 0.0002% (sun 30 deg) and 0.45% (sun 5 deg), but directions that hit the ground step 1.7% and 8.6%. The march matches the CPU f64 integrator to 0.05%; the LUT is 1.7% and 8.0% low. Its 32 samples per ray crowd quadratically at the camera, which suits a camera on the ground and not one looking down through 100 km of thin air to a dense layer at the far end. Dive ground pixels do not use this path (aerial perspective), so the visible effect is in `atmosphere.sky_sh9` at altitude.

## Acceptance criteria

- Ground-direction mean step at the 100 km crossing <= 1% at sun 30 and 5 deg (`lut_switch_delta` prints it).
- `sky_view_matches_cpu_ray_march`, `sky_radiance_rmse_gate` and the timing do not regress beyond noise.

## Notes

First try: sample placement towards the ray's lowest point when that is the far end (as `ap_boundary` does for the aerial march).
