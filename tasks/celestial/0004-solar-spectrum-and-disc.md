---
id: celestial-0004
layer: celestial
title: Solar spectrum, top-of-atmosphere irradiance per channel, limb-darkened disc radiance
status: review
owner: claude-agent-sky2
branch: celestial/0004-0005-sun-and-stars
claimed_at: 2026-12-10
depends: [celestial-0002]
metric: celestial.solar_irradiance_err
---

## Goal

Publish `sun_irradiance_toa` (Rec.709 channels, distance-scaled), `sun_spectral_irradiance(lambda)` and `sun_disc_radiance(mu)` as in the spec's planned outputs, so `atmosphere` stops using a constant.

## Context

- Spectrum: TSIS-1 HSRS (Coddington et al. 2021), ingested to `$STW_DATA/raw/celestial/`, licence confirmed and recorded in the README dataset table.
- Limb darkening: Neckel and Labs 1994 polynomial coefficients per wavelength; replace the UNVERIFIED single-number summary in the README with the measured values.
- The colour convention must match `atmosphere` exactly (CIE 1931 2 deg, XYZ to linear Rec.709). Share the integration code with atmosphere-0007 rather than writing it twice.

## Acceptance criteria

- `celestial.solar_irradiance_err` <= 0.1%: the disc integral of `sun_disc_radiance` equals the spectrum's integrated irradiance, and the total matches TSI 1,360.8 W/m^2 x (1 au / r)^2.
- Centre-to-limb profile at 450, 550 and 650 nm matches Neckel and Labs to 1%.
- Unit test for the January vs July irradiance ratio (1.069).
