---
id: atmosphere-0009
layer: atmosphere
title: "Twilight 35% too bright and the horizon band 10 to 15% dark"
status: review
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

## Result (claude-agent-sky4, 2026-12-11)

Commits `a442f28` (CPU diagnostics: MS LUT size and axis, brute-force second order, tabulated profiles, delta-M), `27a9d7b` (MYSTIC horizon rows, `compare.py horizon_vs_mystic`), `69c3889` (fix). Every suspect logged in `layers/atmosphere/experiments.jsonl`.

| Metric | Before (shipping) | After (GPU shipping path) | Gate |
|---|---|---|---|
| `atmosphere.twilight_radiance_rmse` | 36.8% (-4: 50.7%, +2: 12.2%) | **19.5%** (-4: 25.9%, +2: 9.3%) | <= 25% PASS |
| `atmosphere.sky_radiance_rmse` luminance | 8.50% (5/15/30/60: 11.5, 8.4, 7.0, 6.2) | **5.88%** (7.7, 5.8, 5.2, 4.3) | <= 8.50% PASS |
| `atmosphere.sky_radiance_rmse` u'v' | 0.0080 | **0.0075** | <= 0.0080 PASS |
| Horizon band (view zenith 75 to 89.5) vs MYSTIC, sun 5 / 15 | 16.4% / 13.5% (bias -16% / -13%) | 6.9% / 7.4% (bias -6% / -7%) | not gated |
| `atmosphere.ground_irradiance_err` (CPU) | 0.8% max (diffuse at 5 deg -7.6%) | 0.44% max (diffuse at 5 deg -1.6%) | <= 5% |

What each suspect turned out to be:
0. (Not on the list, the main cause.) The MS LUT's 32 linear texels in cos sun zenith (3.7 deg apart): bilinear interpolation of psi's steep decay made the -4 deg sky 35% too bright. Converged LUT: twilight 21.0%. Fixed with a quadratic axis, 64 x 32.
1. Isotropic MS: brute-force second order shows Hillaire's isotropic first scattering loses 20 to 25% of the second-order energy at sun 2 to 5 deg (none at 30); the real phase for the first scattering is kept. The angular shape (2.4 to 5x towards the sun) is not representable by a dipole term; not adopted.
2. Rayleigh profile: the true afglms profile alone makes twilight worse (37.6%); the missing stratospheric and free-tropospheric aerosol (8x at 20 km) is what lights the -4 deg glow (aerosol profile alone: 14.4%). Measured, not shipped: needs a layered density profile in the contract (overlaps 0006). All profiles plus the shipped fixes: twilight 10.3%, sky 5.6%.
3. Horizon band: real (MYSTIC agrees with DISORT within 2 to 3% there). Cause: the aerosol forward peak treated as extinction for light that scatters again. Fixed with delta-M (10 deg, f = 0.13) and the TMS correction.

Timing: within the 0.5 ms budget. RTX 4070 SUPER, exclusive `tools/gpu-lock`, 1 ms busy pass ahead, P0 for the whole run (2,730 MHz median, 160 of 164 nvidia-smi samples at P0, the 4 at P8 before the warm-up), load average 1.3 to 1.7, desktop state not checked (the machine drives four monitors). `sky-bench timing 3000`: `atmosphere.sky` 0.0209 p50 / 0.0217 p99 ms, `atmosphere.composite` 0.0287 / 0.0338, sum 0.056 ms p99 (was 0.049; the extra delta-M throughput and transmittance alpha). `atmo-bench timing 2000`: `atmosphere.lut` recompute 0.081 p50 / 0.085 p99 ms (was 0.057 p99; twice the MS texels plus the phase lookups), only on frames where params change: worst frame 0.141 ms. The recompute is now 70% over its provisional 0.05 ms slice (was 9% over): a slice question for the lead, not a budget breach.

Still open: the glow towards the sun at -4 deg is still 2 to 4x too dark (needs the layered aerosol profile), and the anti-sun horizon at -4 deg is 0.56x (Earth's shadow edge). Chromaticity: a 3x3 RGB colour matrix fitted on the spectral model cut u'v' by 0.003 on the earlier model variants (0.0081 -> 0.0051 shipping, 0.0090 -> 0.0061 real-phase; CPU, not re-measured on the final model, not implemented: a contract colour decision for the lead).
