# ADR 0144: Sky, sun and haze in four bands, one matrix to colour

- Status: Proposed
- Date: 2026-12-24
- Layers: atmosphere, and everything that reads its light (celestial, clouds, water, terrain, apps/stw)
- Supersedes: the band factors on scattering (atmosphere-0014)

## Context

The atmosphere computed light at 630, 550 and 445 nm and called the result red, green and blue. A display channel is not one wavelength. Against the spectral reference (81 wavelengths, checked with libRadtran MYSTIC) the worst group of rays was 30% off in colour, mostly red over green near the horizon and in twilight.

## Decision

1. The atmosphere works at four wavelengths: 620, 560, 460 and 440 nm. In shaders a `float4` is bands and a `float3` is colour.
2. The transmittance table holds the logarithm of the three air columns (Rayleigh, aerosol, ozone). Its alpha held the aerosol column, so it had no free channel for a fourth band; columns have no wavelength in them, so any number of bands reads them.
3. All other atmosphere tables use the alpha channel, which held a constant 1, as the fourth band.
4. Bands become linear Rec.709 in two functions only, both in `atmosphere.slang`, with twins in `model.rs`:
   - `scattered_to_rgb`: scattered light, through the 3 x 4 matrix `BANDS_TO_RGB`.
   - `beam_to_rgb`: transmittance of a beam or of the air in front of a surface, through the same matrix divided by its row sums, so clear air stays exactly white.
5. The published functions (`sky_radiance`, `sun_radiance`, `aerial_transmittance` and the rest) still return linear RGB. No consumer sees bands.
6. Surfaces and clouds keep RGB albedo. Light becomes RGB first, then meets the albedo.
7. Aerosol scatters already scattered light by `diffuse_aerosol`: 1 - a P2(view elevation), not evenly. The sky is brightest near the horizon and aerosol scatters forward, so level rays gain and steep ones lose. The size a is computed from the light's second Legendre moment in the engine's own table and that of the aerosol phase function, not fitted to the reference: 0.15 at sun 61 degrees, 0.45 at 5. The fade from sun 0 to -6 is a choice made after a test: the formula alone asks for more there, light then comes from one side, and a larger a made the -6 degree horizon worse.

## Numbers

Matrix fit, r/g and b/g against the reference, worst held-out group: 0.302 with the old wavelengths, 0.033 with these four.

Engine model on the CPU against the reference, aerosol optical depth 0.05, eye at 1.3 km (the valley floor). Rms error in percent: before, four bands, four bands with decision 7. Suns 73, 2 and -3 degrees were never fitted.

| Sun | Part | luminance | r/g | b/g |
|---|---|---|---|---|
| 73 | high sky | 3.2, 2.8, 2.6 | 2.1, 1.5, 1.5 | 2.0, 2.2, 2.2 |
| 73 | horizon | 2.1, 2.1, 1.0 | 6.4, 1.3, 1.2 | 2.7, 2.4, 2.6 |
| 73 | haze | 5.4, 5.5, 3.7 | 2.0, 1.2, 1.2 | 1.0, 1.3, 1.6 |
| 5 | high sky | 2.9, 2.8, 0.8 | 7.7, 1.0, 0.8 | 1.6, 1.4, 1.2 |
| 5 | horizon | 1.5, 3.1, 4.4 | 10.3, 4.2, 3.1 | 10.0, 6.0, 4.2 |
| 5 | haze | 4.0, 5.4, 3.8 | 3.8, 5.2, 4.1 | 8.0, 5.1, 3.5 |
| 2 | high sky | 3.1, 2.6, 0.6 | 7.4, 2.5, 2.3 | 3.1, 1.3, 1.1 |
| 2 | horizon | 2.3, 2.5, 6.4 | 14.3, 6.4, 4.1 | 14.0, 9.9, 6.5 |
| 2 | haze | 2.9, 5.6, 6.2 | 6.1, 9.7, 7.2 | 13.0, 8.7, 5.9 |
| -3 | high sky | 4.4, 3.4, 2.4 | 13.6, 2.7, 2.6 | 4.8, 1.2, 1.1 |
| -3 | horizon | 15.2, 16.4, 18.1 | 8.8, 15.0, 14.2 | 15.4, 7.0, 6.9 |
| -6 | high sky | 10.9, 10.5, 10.6 | 30.5, 5.8, 5.8 | 3.7, 3.4, 3.4 |
| -6 | horizon | 20.8, 19.5, 19.5 | 14.2, 6.1, 6.1 | 23.7, 13.2, 13.2 |

What got worse: luminance of the horizon at sun 5 and 2 and at -3, and r/g of low-sun haze (2 degrees: 6.1 to 7.2; 0 degrees: 6.9 to 10.6) and of the horizon at -3.

## Known limits

- The high day sky with aerosol is still 2% too bright at suns 60 and 73 (2.5 to 3% before decision 7); at suns 5 and 2 it is within 0.3% on average.
- From 1.7 km above the ground, haze paths by day are about 25% too dark, before and after. The density profile has one node per kilometre there and gives about half the reference's aerosol (known from scout-skylight).

## Light in bands on an RGB albedo

The engine multiplies the RGB of the light by the RGB of the surface. The error against 41 wavelengths, for 49 measured spectra of leaves, needles, grass, rock and snow (`tools/reference/rgb_albedo_error.py`), rms and worst in percent:

| Light | luminance | r/g | blue as share of luminance |
|---|---|---|---|
| sun at 60 deg | 0.2, 0.6 | 0.3, 0.7 | 0.4, 1.4 |
| sun at 5 deg | 1.1, 3.6 | 2.0, 6.3 | 2.8, 7.4 |
| sun at 2 deg | 2.0, 7.1 | 5.1, 14.3 | 4.0, 9.9 |
| zenith sky, sun at 60 deg | 0.9, 3.6 | 2.5, 8.9 | 2.9, 8.8 |
| zenith sky, sun at 5 deg | 1.2, 5.0 | 5.4, 17.8 | 4.2, 11.6 |
| zenith sky, sun at -6 deg | 1.9, 7.0 | 11.4, 34.2 | 8.2, 20.8 |
| sun at 60 deg, seen through 30 km of air | 1.0, 2.8 | 1.3, 5.2 | 2.0, 5.2 |

Yellow aspen leaves are the worst case almost everywhere. This error is not new: the old three channels met an RGB albedo in the same way. Removing it needs surfaces in bands too.

## Cost

No new textures. The parameter block and the frame block each grow by a few `vec4`. Pass timings are not measured yet.
