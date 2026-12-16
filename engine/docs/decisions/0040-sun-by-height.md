# ADR 0040: The direct sun by the lit point's height (sun-by-height table, per-pixel key light)

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** atmosphere, lighting-gi, apps/stw (surface resolve, `Lighting`, `SUN_FADE_DEG`), terrain, geology (rock), trees-conifer (stand), trees-broadleaf, grass, snow-ice

## Context

Every surface pass lights with one per-frame sun, `sun_w`: celestial's top-of-atmosphere irradiance times the transmittance from the ground under the camera, with the sun lifted to at least `SUN_FADE_DEG.1` and faded out over that window for the whole frame. Two things are wrong at last light.

1. **Colour by altitude (atmosphere-0017).** At sun 1.9 deg the 3.0 km summits get the 1.3 km beam: r/g 2.70 where libRadtran has 2.09 at 3.0 km (bench/snow/alpenglow, after atmosphere-0016's band-integrated sun). That is about 1.4 times too much air.
2. **Sunset by altitude (lighting-gi-0015).** The sun sets for the frame at the nadir's elevation. The crest 2 km above the valley keeps the sun until about -2.3 deg and the floor loses it at about -0.8 deg, but the global fade cannot do both. Fading at -1.1 deg kills the crest's alpenglow at -0.4 deg; fading later leaves the floor lit.

`stw_atmosphere::sun_irradiance_at` already answers both for a point: it is 0 when the path hits the planet, which includes the horizon dip at the point's height, and the transmittance grows smoothly as the path rises off the ground. Refraction is in the path (atmosphere-0016).

## Decision

1. **Atmosphere publishes a sun-by-height table** each frame: the direct sun irradiance (band-integrated, `sun_by_height`) at N heights above the atmosphere's ground along the local vertical under the camera, for the true (not lifted) sun direction. Today N is 16 at 250 m steps (0 to 3.75 km), CPU, recomputed only when the sun or the nadir moves (cached with the existing sun cache). The sun's direction is shared across the frame, and its change over the visible terrain (about 50 km, 0.45 deg of arc) is ignored, as it is today.
2. **Lighting owns the per-pixel key radiance.** `lighting.sun`'s `KeyLight.radiance` stops being the camera's stub. It becomes table(height of the pixel) x `light.sun_vis`, in the same normalisation every pass uses now (`sun_w` units: the table over the reference sun `e_ref`).
3. **Surface passes read lighting's per-pixel sun instead of `sun_w`.** Covered: terrain, rock and snow through the app resolve, the conifer stand, broadleaf trees and grass. `sun_w` stays as the reference (`e_ref`) that the passes' sky and exposure normalisation uses.
4. **`SUN_FADE_DEG` goes.** The frame-wide fade is replaced by the table, which is 0 below the height's horizon. `e_ref` stays the lifted sun at the ground, so the per-channel normalisation in `Lighting::new` never divides by 0. The `gamut_floor` (2% luminance per channel, atmosphere-0016) also holds the table's ratio away from 0 inside the gamut-mapped band.

The narrow first step is already on branch atmosphere/0017-sun-by-height. Behind `STW_SUN_HEIGHT` (on by default; 0 for A/B), the app resolve multiplies terrain's and rock's direct-sun term by table(h)/table(ground) with the lifted sun. That gives decision 1 plus part of 3, without the sunset part.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Per-pixel GPU `sun_radiance(pos)` from the transmittance LUT | The LUT is monochromatic (13 to 30% too yellow below 2 deg) until atmosphere-0018, and it costs a LUT fetch per pixel per pass. The 1D table is 16 values in a uniform and exact in the band sense. Once 0018 lands, the table can be read from the LUT instead. |
| One sun per scale band (B1 to B4) | Altitude, not distance, sets the air mass. A far summit and a near valley floor share a band. |
| Keep the global fade, tune the window | Tested in time-slider-0001: no single window keeps the crest lit and the floor dark (see lighting-gi-0015). |
| A wider lighting colour space for the out-of-gamut beam | Not worth an ADR today (lead, 2026-12-12). `gamut_floor` stays. |

## Consequences

- One shared function of height, so every pass agrees on what "the sun at this point" is. Scale consistency (rule 4): the stand, grass and trees on a summit get the same whiter beam as the rock beneath them.
- Each pass that shades with `sun_w` changes one multiply, but there are six of them. The narrow step touched only the app resolve.
- The table ignores the sun direction's change across the view and the terrain's own horizon. The second is `lighting.sun`'s occlusion, unchanged.
- The table runs to 3.75 km above the 1.3 km ground (5 km MSL). Higher points clamp, which is fine for the Wasatch. Aircraft and orbit views use the camera's own sun (the clamp's last entry is close to it there; check in the orbit test).
- Cost: CPU about 16 path integrals per sun change (cached); GPU one uniform read and a lerp per pixel per pass.

## How we would know we were wrong

- The crest-and-floor twilight series (lighting-gi-0015's acceptance) still needs a fade window. That would point to the table's height resolution or a missing horizon term.
- Visible banding along 250 m height contours on a long lit slope at last light. Then the step is too coarse or interpolation in ln(T) is needed.
- The summits' r/g at 3 km differs from libRadtran at 3.0 km by more than 5% in F3-type views, after the white-balance path is accounted for.
