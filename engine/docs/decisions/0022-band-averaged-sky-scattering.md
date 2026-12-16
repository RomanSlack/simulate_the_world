# ADR 0022: Band-averaged scattering coefficients for the three-channel sky

**Status:** Proposed
**Date:** 2026-12-11
**Affects:** `atmosphere` (`AtmosphereParams` and `AtmosphereGpu` contract, presets, reference gates), every consumer of `sky_radiance`, `sky_irradiance` and aerial perspective (`lighting-gi`, `clouds`, `water-lakes`, `ocean`, `celestial` include `atmosphere.slang`)

## Context

The engine evaluates each linear Rec.709 channel at one wavelength: 630, 550 and 445 nm (atmosphere-0003). Those wavelengths were chosen so a channel's direct-beam transmittance equals the CIE-weighted transmittance over the solar spectrum. Light that reaches the eye by scattering is weighted by the scattering coefficient as well, and the Rec.709 red colour-matching function (the XYZ-to-Rec.709 row applied to CIE 1931) is negative from 465 to 550 nm. For Rayleigh scattering the band average of the red channel is therefore 0.88 of its 630 nm value. One set of wavelengths cannot serve both: atmosphere-0003 measured the sky chromaticity error rising from 0.0057 to 0.0080 u'v' when the channels moved to 630/445.

Measured against libRadtran (atmosphere-0013, 0014), the sky is 5.3 to 11.4 deg more violet in CIELAB hue at every sun elevation (-4 to 64 deg). atmosphere-0013 tried a 3x3 matrix fitted to the spectral model: it was ill-conditioned, failed at sun 5 deg when left out, and was not shipped.

## Decision

1. `AtmosphereParams::scattering_band: [[f32; 3]; 2]`: per-channel factors on the Rayleigh and aerosol scattering coefficients, applied to scattering only (single scattering, the multiple-scattering LUT, aerial in-scatter). Extinction, and therefore every transmittance and the sun, keeps the channel wavelengths. GPU: `AtmosphereGpu::band_ray`, `band_mie` (appended; `sample_medium` in `atmosphere.slang`, `Model::medium` on the CPU).
2. The factors are arithmetic, not a fit: for channel c, b_c = [integral w_c E0 beta dl / integral w_c E0 dl] / beta(l_c), with w_c the Rec.709 channel's colour-matching function, E0 the Kurucz solar spectrum (5 nm), beta the Rayleigh shape of Bodhaine et al. (1999) or the aerosol power law through the preset's three coefficients (Angstrom 1.25). `tools/reference/scattering_band.py` prints `SCATTERING_BAND_KURUCZ_REC709` = Rayleigh [0.8837, 1.0222, 1.0146], aerosol [0.9749, 1.0126, 1.0082]. It is exact for optically thin single scattering of sunlight.
3. Shipped now only in the Valley View preset `natural_present_slc_clean_summer()` (version 5). `natural_present_slc()` and `hillaire2020()` use `SCATTERING_BAND_NONE` (factors 1), so The Dive is unchanged.
4. **For a human to accept:** use `SCATTERING_BAND_KURUCZ_REC709` in every Natural Present preset (The Dive). That needs the sky gates re-baselined (they get better, numbers below) and `orbit_shots_check.py` on the live app.

## Results (atmosphere-0014, CPU LUT path, L40S pod)

| Scene | Metric | Factors 1 | Band factors |
|---|---|---|---|
| Valley View, sun 64.4, AOD 0.050, vs libRadtran | sky dE2000 p95 / median | 3.40 / 1.75 | 2.79 / 0.44 |
| same | mean hue offset (deg) | +5.25 | -0.29 |
| Dome, AOD 0.082, sun -4 / 2 / 5 / 15 / 30 / 60 | dE2000 median | 3.81 / 4.96 / 4.22 / 3.06 / 2.44 / 2.12 | 2.51 / 2.02 / 1.69 / 1.29 / 1.23 / 1.18 |
| same | dE2000 p95 | 6.66 / 10.40 / 6.75 / 5.05 / 4.13 / 3.45 | 7.00 / 9.12 / 6.89 / 4.34 / 4.07 / 3.32 |
| same | mean hue offset (deg) | 11.4 / 8.3 / 6.3 / 6.2 / 6.0 / 5.5 | 3.0 / 0.0 / 0.3 / -0.1 / -1.1 / -1.2 |
| GPU sky-view LUT vs CPU march (clean-summer preset) | daylight luminance rms; blue/red max | 0.49% (slc); - | 0.42%; 0.55% |

Live app, photo-matched (engine at photo vv003's place, time, heading, fov and EXIF exposure): sky hue within 1 deg of the photograph from the top of the frame to the ridge. Cost: two extra multiplies per medium sample, 32 bytes of uniform; not timed.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| 3x3 colour matrix on sky radiance (atmosphere-0013) | Fitted, ill-conditioned, wrong at low sun because it also recolours the direct and twilight light |
| Back to 680/550/440 nm for all terms | Breaks the direct beam (red 18% off at sun 15 deg, atmosphere-0003) |
| 6 to 15 wavelengths in the LUTs and the sky-view march, integrated to XYZ (Bruneton's spectral mode) | Exact for multiple scattering and twilight too, but triples or more every LUT, the sky-view and aerial passes and their consumers; the band factors already remove the measured offset. The path if twilight colour gates need it |
| Band factors weighted by the reddened light at each scattering point | More exact at twilight (the -4 deg p95 rose 6.66 to 7.00 with fixed factors); needs per-sample weights; later if twilight colour is the binding error |

## Consequences

- Clear skies lose their violet cast at every sun elevation; the aerial-perspective veil on distant ranges shifts the same way (less red in-scatter).
- `AtmosphereParams` and `AtmosphereGpu` gain fields: code building the params literally must set `scattering_band` (`..preset` does it). `atmosphere.slang`'s struct grew; consumers that include it recompile, no source change.
- In multiply scattered light the factors are an approximation (the light being scattered is bluer than sunlight); the dome results include that.

## How we would know we were wrong

A spectral reference (libRadtran or a 15-wavelength engine run) shows the band-factor sky further from it than the factor-1 sky at some sun elevation in daylight, or twilight colour gates (MYSTIC, -4 deg) degrade beyond their noise. Measured so far: daylight better everywhere, twilight median better (3.81 to 2.51) and p95 slightly worse (6.66 to 7.00).
