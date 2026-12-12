---
id: atmosphere-0018
layer: atmosphere
title: "Band-integrated transmittance in the GPU LUT (sky, aerial perspective, sun_radiance consumers)"
status: open
owner:
branch:
claimed_at:
depends: [atmosphere-0016]
metric: sky and aerial-perspective r/g at sun 0.5 to 4 deg vs libRadtran; sun_radiance(pos) vs the CPU band sun
---

## Goal

atmosphere-0016 made the CPU direct sun (`sun_irradiance_at`, the per-frame sun_w) band-integrated. The GPU transmittance LUT is still monochromatic at 630/550/445 nm. Everything that reads it is still too yellow at grazing sun, by 13 to 30% in r/g below 2 deg:
- the sky and aerial perspective;
- `sun_radiance(pos)` for clouds (`march.slang`), lakes, rivers, and lighting's key light once it is per pixel.

It also disagrees with the CPU sun that lights terrain.

## Context

- CPU method: `layers/atmosphere/src/model.rs` `sun_band_transmittance`. Path columns of Rayleigh, aerosol and absorber, spread over 380 to 780 nm and weighted by Kurucz x CIE -> Rec.709; tables in `src/sun_band_table.rs`.
- The LUT stores T(r, mu) per channel. A band LUT can store the three columns per texel and evaluate the 81-wavelength sum, or store the band T directly. The second costs nothing at lookup, but the LUT has to be rebuilt when the aerosol (`--aod`) changes, as it already is.
- The scattered light (sky) uses scattering at the channel wavelengths with band factors (atmosphere-0014). Its low-sun colour needs the same band treatment, or at least an attenuation of the in-scattered light that is band-consistent.
- `irradiance.rs` `sun_radiance_matches_cpu_integrator` compares against `sun_irradiance_mono_at`. Switch it to the band sun when this lands.
- Out-of-gamut grazing light: keep `gamut_floor` (2% luminance floor), accepted by the lead on 2026-12-12.

## Acceptance

- GPU `sun_radiance` within 1% of the CPU band sun (`sun_irradiance_at`).
- Sky r/g near the sun at 1 and 2 deg compared with libRadtran (`bench/snow/alpenglow`, layers/atmosphere/tools/reference); diff documented.
- F3 (wasatch-alpenglow) and the owner view before and after; orbit_shots_check 6/6; atmosphere passes within budget.
