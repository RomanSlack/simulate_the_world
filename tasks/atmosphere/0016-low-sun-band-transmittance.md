---
id: atmosphere-0016
layer: atmosphere
title: "Low sun: band-integrated direct-sun transmittance (and refraction) instead of 630/550/445 nm"
status: claimed
owner: claude-agent-terrain5
branch: atmosphere/0016-low-sun-band-transmittance
claimed_at: 2026-12-12
depends: []
metric: direct-sun r/g and b/g at sun elevation 0.5 to 4 deg vs libRadtran (bench/snow/alpenglow/compare.json), engine / LRT toward 1
---

## Goal

The direct sun at grazing elevations is 13 to 30% too yellow in r/g (and too high in b/g) against libRadtran, which pushes alpenglow on the Wasatch snow toward peach. Make the direct beam's colour match libRadtran within 5% in r/g and 0.02 in b/g from 0.5 deg up, without breaking the higher-sun numbers.

## Evidence (snow-ice-0002, 2026-12-12)

Method and scripts: `bench/snow/alpenglow/` (lrt_direct.py, engine_sun crate, compare.py, compare.json).
- libRadtran 2.0.6, same setup as `layers/atmosphere/tools/reference/libradtran_ref.py` (afglms cut at 1.3 km, OPAC continental clean, AOD550 0.050, Kurucz 5 nm, CIE 1931 to linear Rec.709). The direct beam goes along a spherical-shell ray through libRadtran's own layer optical depths. DISORT pseudospherical agrees with it within 0.5% at 1.3 km. Plane-parallel is unusable below 2 deg.
- Engine: `stw_atmosphere::sun_irradiance_at` with `natural_present_slc_clean_summer()` (the `--stand` profile), the same call as `ground_irradiance` in apps/stw/src/engine.rs.

Linear Rec.709 r/g, b/g of the direct beam:

| alt | el | libRadtran | engine | engine/LRT r/g |
|---|---|---|---|---|
| 1.3 km | 0.5 | 5.68, -0.128 | 3.97, 0.024 | 0.70 |
| 1.3 km | 1.0 | 4.16, -0.057 | 3.13, 0.045 | 0.75 |
| 1.3 km | 1.9 | 2.92, 0.049 | 2.37, 0.099 | 0.81 |
| 1.3 km | 4.0 | 1.95, 0.243 | 1.73, 0.248 | 0.89 |
| 1.3 km | 10 | 1.40, 0.535 | 1.34, 0.533 | 0.96 |
| 3.0 km | 0.7 | 3.06, 0.023 | 2.45, 0.079 | 0.80 |
| 3.0 km | 1.9 | 2.15, 0.174 | 1.87, 0.182 | 0.87 |

Negative b/g: the real beam is outside the Rec.709 gamut.

Cause: the engine's transmittance is monochromatic at 630/550/445 nm. At grazing sun the spectrum within each Rec.709 band is steep, so the band-integrated red transmittance is well above T(630). Collapsing libRadtran's own spectra the engine's way gives r/g 2.83, b/g 0.042 at 1 deg (true 4.16, -0.057), which reproduces the error. At 550 nm the engine's transmittance matches libRadtran exactly (0.0152 at 1 deg, 1.3 km).

## Approach to try first

A band-integrated sun transmittance: per channel, integrate the solar spectrum times the CIE-to-Rec.709 response times exp(-tau(lambda) m) over the optical depth, or tabulate an effective-wavelength correction as a function of slant optical depth (one small 1D LUT per channel).

## Refraction (notes)

Neither model refracts the beam. The engine lights with celestial's geometric direction (`sun_dir_from`); refraction is applied only to drawing the disc. With Bouguer refraction the true beam is less red: at 3.0 km and 0.7 deg geometric, r/g is 2.84 and b/g 0.049, at an apparent elevation of 0.98 deg. At 0.5 deg geometric the apparent elevation is 0.35 deg higher. Include refraction in the airmass, or decide explicitly not to.

## Acceptance

- compare.py rerun: engine/LRT r/g within 0.95 to 1.05 and b/g within 0.02 at 0.5, 1, 2, 4 and 10 deg, at both altitudes.
- Summer owner view and vv014 diffs explained; orbit_shots_check 6/6.
