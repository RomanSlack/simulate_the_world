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

## Numbers

Matrix fit, r/g and b/g against the reference, worst held-out group: 0.302 with the old wavelengths, 0.033 with these four.

Engine model on the CPU against the reference, aerosol optical depth 0.05, rms error in percent, old then new. Suns 73, 2 and -3 degrees were never fitted.

| Sun | Part | r/g | b/g |
|---|---|---|---|
| 73 | high sky | 1.9, 1.7 | 1.8, 1.9 |
| 73 | horizon | 7.6, 2.4 | 2.4, 2.1 |
| 5 | high sky | 8.9, 0.8 | 1.3, 1.2 |
| 5 | horizon | 9.8, 3.6 | 9.9, 5.8 |
| 2 | high sky | 9.0, 2.2 | 2.5, 1.0 |
| 2 | horizon | 14.5, 5.9 | 14.5, 9.5 |
| 2 | haze | 8.2, 7.6 | 10.7, 7.4 |
| 0 | haze | 7.5, 16.6 | 10.6, 7.6 |
| -3 | high sky | 13.8, 2.6 | 4.6, 1.0 |
| -3 | horizon | 10.8, 11.3 | 17.1, 10.8 |
| -6 | high sky | 31.7, 5.8 | 3.2, 3.0 |
| -6 | horizon | 16.2, 5.3 | 20.8, 12.1 |

Two groups got worse in r/g: haze with the sun on the horizon, and slightly the horizon at -3 degrees. Without aerosol the same haze group improves from 20.3 to 4.6, so what is left comes from how the model scatters light in aerosol, not from the bands.

## Known limits

- With aerosol, the high day sky is 2 to 4% too bright and haze paths are about 15% too dark, before and after this change. Aerosol scatters forward, and the model spreads light that has already scattered once evenly over all directions. Two corrections were tried and not kept (`experiments.jsonl`): each traded the high sky against the horizon.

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
