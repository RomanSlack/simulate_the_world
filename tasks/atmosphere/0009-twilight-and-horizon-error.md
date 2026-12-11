---
id: atmosphere-0009
layer: atmosphere
title: "Twilight 35% too bright and the horizon band 10 to 15% dark"
status: claimed
owner: claude-agent-sky4
branch: atmosphere/0008-0009-albedo-twilight
claimed_at: 2026-12-11
depends: [atmosphere-0004]
metric: atmosphere.twilight_radiance_rmse
---

## Goal

Bring `atmosphere.twilight_radiance_rmse` from 36.8% to the provisional 25% gate, and remove the dark horizon band that is now the largest part of `atmosphere.sky_radiance_rmse` (8.5%).

## Context

Found in atmosphere-0003 and still there after atmosphere-0004 (numbers in `layers/atmosphere/experiments.jsonl`, 2026-12-11):

- Sun -4 deg vs MYSTIC: luminance 50.7% rms, +35% bias. Not uniform: the zenith and the anti-sun half are 1.3 to 1.7x too bright, while the twilight glow towards the sun is too dark (0.25x at view zenith 80 to 85 deg, azimuth 0; gallery 2026-12-11 `182-atmosphere-sky-view-error-vs-libradtran.png`). Sun +2 deg: 12.2%, -9.5% bias.
- Sun >= 5 deg vs DISORT: the band within about 10 deg of the horizon is 9 to 17% dark at every sun elevation (row bias -0.13 to -0.26 at view zenith 75 to 89.5 deg at sun 5 deg). Sun 5 deg alone is 11.5%.
- Not RGB: the 81-wavelength run of the same model has the same luminance error (twilight 36.6%, sky 8.7%), so more wavelengths will not fix it.
- Not the aerosol phase function: replacing Henyey-Greenstein with the OPAC table changed twilight by 0.02 points.
- Not the sky-view LUT: the GPU path is within 0.35% rms of the 128-sample f64 ray march.

Suspects, in the order to test them:
1. Hillaire's isotropic multiple-scattering approximation (second order and above treated as isotropic, infinite-order geometric sum) in Earth's shadow. First measurement (atmosphere-0004, `STW_NO_MS=1 sky-bench cpu-dome <dir>`): at sun -4 deg single scattering alone is 35% too dark (mean bias -0.35) and the full model 35% too bright (+0.35); multiple scattering is 50% of the engine's radiance there, so it is about 2x what MYSTIC implies, if single scattering is right. At sun 30 deg the split is 37% MS with the total unbiased. Start here: compare the MS LUT with a brute-force second-order integral in the shadow, and check the sun-transmittance lookup the MS LUT uses below the geometric horizon.
2. The single-exponential Rayleigh profile (1.6x too dense at 30 km, 2.4x at 50 km against afglms; same cause as the limb, task 0006). At -4 deg the sunlit air is high up, so this inflates single scattering. A tabulated 1D density profile would fix both.
3. Horizon darkness: aerosol optical depth along near-horizontal paths (the 2.84 km exponential fit vs OPAC's mixing layer plus free troposphere), and multiple scattering of the forward-peaked aerosol phase, which the isotropic MS LUT cannot represent.

## Acceptance criteria

- `atmosphere.twilight_radiance_rmse` <= 25% (sun -4 and +2 deg vs MYSTIC), measured through `sky-bench dome` and `compare.py`.
- `atmosphere.sky_radiance_rmse` does not regress (<= 8.5% luminance, <= 0.0080 u'v').
- Each suspect tested and logged in `experiments.jsonl`, kept or reverted.
- Any timing change taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded.
- No em-dashes.
