# ADR 0144: Sky, sun and haze in four bands, one matrix to colour

**Status:** Proposed (replaces the band factors of ADR 0022 when accepted)
**Date:** 2026-12-25
**Affects:** atmosphere, and everything that reads its light (celestial, clouds, water, weather, terrain, apps/stw)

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

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Three better wavelengths and a 3 x 3 matrix | worst held-out group 0.143 at best (610, 550, 450 nm), against 0.033 |
| A matrix whose rows sum to 1 for scattered light too | worst held-out group 0.165 |
| Fixed band factors per scatterer (ADR 0022) | right by day overhead, up to 30% off at the horizon and in twilight |
| Surfaces and clouds in bands as well | removes the albedo error below, but touches every material; later |

## Consequences

Whoever samples an atmosphere texture directly must convert it. Weather's air pass did, and is converted here. Adding a band later means another texture, since the fourth channel is now used.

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

- Memory: no new textures, the fourth channel was already allocated. The parameter block grows by one `vec4` and the frame block by two.
- Every frame, sky and composite together: 0.113 ms before, 0.122 ms after (medians of three alternating runs, 1080p, all sky, RTX 4090, shared GPU, indicative).
- One table rebuild: 1.2 ms before, 2.3 ms after (best runs, same conditions; other runs were up to 7.5 and 4.2 ms because the GPU was shared). It happens at the start and when the camera's planet radius changes by a whole kilometre, every 100 to 200 km of north-south flight (back-sky's a10d46c0 rounds it to 8 km and so removes most of these). That is one frame 1.1 ms longer than before, against a 0.05 ms budget for the recompute that was already exceeded.

## In the engine

Before and after on one pod: the ten review views change by 0 to 5 codes on average; part of that is automatic exposure, which also moves between two identical runs (`owner`). Visible changes: no violet over the ocean from orbit, neutral instead of greenish clouds at sunset, an orange glow at sun -4. The numbers above say the sky moved towards the reference; clouds were not compared with one.

At sun -7, on the branch before `swarm/mh-5-night`, the sky read teal. The light was right (hue under that frame's white balance: reference 203 to 205, engine 203 to 204), but the automatic white balance cut blue to 0.67; the old sky was 30% too red, which hid it. With night merged the same view is blue over an orange horizon. On that branch, three bands against four: a judge who did not know which was which chose four at sun -7 for its colours, and named what is still wrong there: the glow is too bright in the middle, the pink band too strong.

## How we would know we were wrong

A measured sky spectrum of this site whose r/g or b/g the engine misses by more than 10% at sun 5 or higher, or a daytime photo of the valley that the three-band sky matches better.
