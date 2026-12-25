# ADR 0118: One model of a pixel of many plants

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `materials` (owns the function), `trees-conifer` (stand), `shrubs`, `grass`, `terrain` (land far from any drawn plant)

## Context

A pixel of 0.5 to 50 m holds many plants, their shadows and soil. Four passes shade such pixels and each has its own answer for the same stand. Ratio of radiance to page albedo times Lambert, sun beside the camera (owner view, vv009), page luminance as in `examples/veg_compare.rs`:

| Stand (view zenith from the ground normal) | conifer stand | same without `kv` | shrubs statistics | grass | steppe | this function | ray traced |
|---|---|---|---|---|---|---|---|
| spruce and fir, cover 0.60 (68) | 1.00 | 0.88 | not its plant | | | 0.64 | 0.62 |
| oak thicket, cover 0.60 (73) | 1.00 | 0.68 | 0.38 | | | 0.61 | 0.60 |
| sagebrush, cover 0.16 (86) | | | 0.67 | | 0.94 | 0.58 | 0.59 |
| bunchgrass, cover 0.55 (86) | | | | 1.32 | 0.94 | 1.27 | 1.23 |

MODIS kernel shapes give 0.60 to 0.85 for these views and 1.05 to 1.20 for vv001 (ADR 0036; literature shapes, not measured here).

The stand is Lambert because `kv` pins its mean to `albedo x Lambert` at every view, against ADR 0036 point 4. The shrub statistics are too dark because a crown's mean shading is taken over neighbours that shade it by height only, whatever the view. The conifer crowns' direct term is that of a whole lit sphere: an oblique view of a dense stand shows only its lit tops (mean error 0.13, now 0.017).

The page (NBAR: nadir view, noon sun) already holds the noon shadow: 0.39 of a spruce pixel at cover 0.60, 0.09 of an oak pixel, 0.03 of sagebrush. Shadow drawn on top of the page counts it twice.

## Decision

`stw_materials::veg_aggregate`, with a shader twin `materials/shaders/include/veg_aggregate.slang`, answers for every pass:

1. `veg_view(cover, form, v, l, n, up)`: shares of the pixel (ground, sunlit ground, sunlit crown) and light on the crowns. Spheroids on a random point process over a slope (Li and Strahler 1992, Strahler and Jupp 1990; overlap of sun and view shadows as Wanner, Li and Strahler 1995). Crown light is integrated over the visible disc of one crown with 12 points, each weighted by the chance that other crowns leave it to the eye and to the sun.
2. `veg_unshadow`: ground and crown reflectances that return the page at the page's own geometry. The only place where satellite shadow is taken out.
3. `veg_terms` and `veg_pixel`: mean, lit part, shaded part, lit share.
4. `veg_keep(area, foot)` = sqrt(A / (A + foot^2)): share of the light and dark contrast left in a pixel. `veg_octave` gives the amplitude per noise octave, `veg_lit_share` applies noise without moving the mean.
5. `veg_skyline`: how much sky crowns hide above a ridge.

A pass keeps the page's mean at the page's geometry only. It does not pin its mean to Lambert at other views. Land with no plant pass takes its factor from ADR 0036.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep each pass's formula and tune | They were tuned by eye against each other, and the errors have opposite signs |
| MODIS kernels (ADR 0036) for everything | No crown size, cover or lit and shaded parts, so no texture. Remains the check and the answer for bare land |
| Bake ray traced tables | 6 inputs (cover, form, slope, view, sun, azimuth). Possible later if 0.3 ms is too much |

## Consequences

- Side-lit and front-lit forest gets darker than today and hotspot views stay bright. Exposure and the photo comparisons of the stand need a new look.
- Cost: 0.28 ms per evaluation for each pixel of 1920x1080 (RTX PRO 4500, shared, so an upper estimate). A pass needs two: now, and at the page's geometry. The second depends on cover, form and latitude only and should become a table. `rock_stand_cover` in stand.slang evaluates it 10 times per rock pixel: bake that before it goes live.
- Not modelled: clumping (passes mix it in outside, as today), trunks, leaves turned to the sun, crowns that are not spheroids. Worst case against ray tracing: 0.15 in the lit share, tufts with the sun 25 degrees up.

## How we would know we were wrong

- `cargo test -p stw-materials --test veg_aggregate` fails: the function left the ray traced crowns.
- With ADR 0036's MODIS weights in hand, a stand's factor at the bench views differs from its cell's by more than 5%.
- At vv014 and the owner view, a blind review prefers the pinned stand.

## State of the code (read 2026-12-25 at 6d5471657, nothing run for this note)

The text above is the proposal as `scout-farfield` wrote it. The code merged so far does part of it:

- **Point 1 is in use.** `trees-conifer/stand` and `shrubs` call `veg_view`. The stand no longer pins its mean to Lambert (`VIEW_MEAN_BOUNDS` is 1 to 1) and reads its reference geometry from a table, so the warning about `rock_stand_cover` under Consequences is dealt with. The table of the Context section describes the passes before this change.
- **Points 2 to 5 have no caller outside `materials`' own tests and example.** The stand and shrubs each keep their own solve that takes the satellite shadow out of the page, so `veg_unshadow` is not yet the only place.
- **`grass`, its steppe and `terrain` do not call the module yet.**
- **Shrubs passes a map-view cover** where `veg_view` wants cover per sloped surface: task shrubs-0009.
