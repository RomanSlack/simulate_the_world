# ADR 0305: Air in the shadow of clouds and mountains loses its sunlight

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** atmosphere (new pass, one new binding in the consumer set), clouds (one more declared read), apps/stw (terrain heights, wiring). Every user of `aerial_inscatter_scaled` gets it.

## Context

- **The gap.** The haze integral (`ap_integrate_parts`, the froxels, the sky-view LUT) knows only the planet's own shadow. It lights all air as if no cloud and no mountain stood in the way. ADR 0037 published the cloud shadow map and named shafts as "a later request". The only exception was a four-tap depth trick in the composite, within 10 degrees of a sun that is on the screen.
- **What is missing is shade, not light.** A shaft is lit air between shaded air. Nothing has to be added; sunlight has to be taken out where it cannot reach.
- **It is weak on a normal day.** Numbers in [the research note](../research/air/air-rays.md). The result must follow from the air that is there, with no strength knob.

## Decision

1. **Subtract a deficit.** Haze = clear-air haze minus the single scattering of the shaded air. Multiple scattering stays: it comes from the whole sky and ground. No shadow gives exactly the old picture.
2. **Pass `atmosphere.air_shadow`** (compute, 160 x 90 columns, 20 slices to 50 km, the first 20 distances of the existing froxels). The step between two froxel slices already is the light scattered there, so the pass integrates no atmosphere again: per slice one froxel read and four reads of each shadow map. Output `atmosphere.air_deficit` in two blocks like `ap_inscatter`, the aerosol block without its phase, which is applied per pixel.
3. **Clouds:** `clouds.sun_transmittance` with the same placement the ground uses, so a shaft meets its shadow on the ground. The shade fades out between cloud base and top.
4. **Mountains:** a shadow-top map, 512 x 512 texels of 200 m, turned to the sun. Per point on the ground: up to which height the air is dark, and how far away the crest is (that sets the width of the edge, 0.53 degrees of sun). Heights come from the 38 m data, the highest of four per texel: a 150 m mean cut the crest in front of the sun down and left a bright wedge on it. One pass per row on the CPU, again when the sun has moved 0.05 degrees. Horizon pages cannot do this: they hold the horizon at the surface, not for air above it.
5. **No cost when absent:** without clouds, and with the sun above 40 degrees, nothing is recorded and the composite skips its reads (`SkyFrame.cam.w = 0`).
6. **Switch:** `STW_AIR_SHADOW=1` turns it on (see Consequences).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Shadow reads inside the 32 x 32 froxels | 1.9 degree columns: a 1 km shaft at 20 km is 3 degrees wide and would smear. |
| March per pixel at low resolution with jitter | Needs depth-aware upscaling and a temporal filter; noise in motion. The volume needs neither. |
| Epipolar sampling (Engelhardt and Dachsbacher 2010; abstract read only) | Best for sharp shafts from a sun near the screen. Our maps are smooth over 100 to 200 m, and the shafts of the opposite side converge at a point that is often off screen. Later, if the edges look soft beside photos. |
| Screen-space radial blur | Not physical, needs the sun on the screen, shows nothing opposite the sun. |
| Dim multiple scattering too | Right under a closed deck, wrong under broken cloud. Belongs to the cloudy-sky work. |

## Consequences

- Off unless `STW_AIR_SHADOW=1` (air-sum, 2026-12-25): in the blanche view the shaded slopes went from 5.4 to 9.8 blue over red (linear) and the exposure rose by 56%. Nobody has checked that colour against a photo.
- Clouds shade the haze only under broken cloud: the effect fades out from 40 to 60% cover over the camera. Under a closed deck the light left is that of a clear blue sky, and the storm view came out darker and bluer than without it (air-sum, 2026-12-25). Replacing that light by the deck's (58c7c32e) was tried and was not enough.
- Whoever changes what `ap_inscatter` holds (four bands) must follow in one line of `air_shadow.slang`.
- `ap_froxel` stays unshaded; a caller that uses it alone (weather's fog march) subtracts `air_deficit_scaled` itself.
- Known fault: a small bright wedge is left on the crest right in front of the sun (sunrise view, x 910 to 980, y 570 to 595). Suspects, not tested: 200 m texels, the edge width right at the crest, slices 3 km thick at 20 km.
- The automatic exposure answers the darker haze (1.1 to 1.4 times brighter in the first pairs). Compare pictures only at a fixed exposure (`--exif N,T,ISO`).
- The first frame reads 1.05 million heights on the frame thread: 160 ms, one reading on pod 7, a visible hitch. Fill the rows over several frames before this is on by default.
- Not covered: shade of the haze seen from above 10 to 15 km, water reflections of the sky, the timed storm deck (it publishes no shadow map).

## How we would know we were wrong

- Shaft contrast against measured or photographed shafts at known haze off by more than a factor of two.
- `gpu_pass_vs_cpu` above 3% of the haze.
- Bands or crawling in slow flight under broken cloud.
