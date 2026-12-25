# ADR 0104. Slope cover: the land colour of mountains as living ground

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** terrain (albedo in `terrain.draw_forward`, new `terrain.drainage`), geology (`rock_unmix`), grass (far canopy), trees-conifer (`pixel_cover` thresholds), the app resolve

## Context

From 100 m to 10 km everything on a mountain that is neither rock nor trees was the 30 m satellite colour, stretched smooth, with four faults:

1. **Neon greens.** The albedo pages hold band reflectances (645, 555, 469 nm) and were lit as linear Rec.709. Bands sample chlorophyll's green peak and red trough; the eye integrates over them. Isolation renders at `olympus-air`: the green is there with grass, shrubs, trees and rock all off, and gone with `--no-albedo`. It is not sky light.
2. **Purple, orange and emerald ground around outcrops.** `rock_unmix` solved the rest of a rock cell per channel and clamped each channel on its own, so a small mismatch of the rock end member became a hue.
3. **Flat mustard sheets.** The grass canopy paints one pigment per community over the land colour out to 8.5 km.
4. **No structure** between the 38 m texel and the pixel: no fall line, no chutes, no scars.

## Decision

1. The bands are converted once, where terrain samples its albedo, with `bands_to_rgb` (materials, optics lane, ADR 0117). Every later reader (rock, stand, shrubs, resolve) sees linear Rec.709. Thresholds tuned on bands take the inverse.
2. `rock_unmix` solves the rest in luminance and keeps the pixel's own hue.
3. Slopes steeper than about 8 to 14 degrees get `slope_cover` (`layers/terrain/shaders/slope_cover.slang`): a mix of green forbs, curing grass, low brush and bare soil. The mix follows the measured greenness, the aspect, the drainage window and six octaves of planet-fixed noise, three of them averaged along the fall line (chutes, rills, and thin stone chutes on steep ribs); the two finest are crowns with dark creases between them. The mix is applied as a ratio around the measured colour, `rho * mix / mean(mix)`, so the measured colour stays the mean in every channel; the mean is a fit made by `layers/terrain/tools/slope_cover_mean.py` (within 1.4 %). Where the measurement is dark (luminance under 0.055, gone by 0.090) the cover is closed forest or brush: no soil and no dry grass there. From 0.9 to 3 m per pixel the contrast falls to 15 %.
4. It is painted by its own screen pass, `terrain.slope_cover`, over `terrain.color`, once per visible pixel. The forward pass hands it the measured colour and the drainage texel in two Rgba8 targets (16.6 MB together at 1080p).
5. `terrain.drainage`: a 1024 x 1024 window of level 19 cells around the camera with contributing area, relief and the 100 m fall line, computed at run time from the height pages. No new data product.
6. The grass canopy gives way to the slope cover between 70 and 200 m on slopes. Flats belong to `valley-floor` with the complementary weight.

## Alternatives considered

| Option | Limitation |
|---|---|
| Rebuild the albedo pages in Rec.709 | Same picture, but every season's pages would have to be rebuilt and republished tonight |
| Tint vegetation in each layer | Four layers correcting the same fault four ways |
| Paint the cover in the app resolve | Shrub gaps and stand gaps read terrain's shade before the resolve and would stay flat |
| Shade the cover inside `terrain.draw_forward` | Built first: 1.2 to 1.8 ms more on an RTX 4090, because 4 px triangles shade each pixel several times |
| Pigments scaled to the measured luminance to the power 0.75 | Built first and withdrawn. Its mean was 18 % low to 19 % high, and the far stand reads tree cover from the pixel's colour, so bright straw and soil streaks deleted trees: closed forest broke into orange shreds at `vv009` |
| Fall line from the shading normal | It changes with the level of detail, so streaks turn while approaching |

## Consequences

`AlbedoStore` on the CPU still returns the bands: a reader there converts them itself.

Detail inside a texel is generated, not measured. The 30 m colour is kept as the mean; the variation inside it is generated. The window follows the camera in steps of 256 cells and fades to neutral at its edge, 8 to 10 km out.

`STW_SLOPE_COVER=0` keeps the converted measured colour alone, for A/B.

## How we would know we were wrong

Streaks slide or pop in motion, the mean slope colour shifts by more than 5% with distance, or `terrain.draw_forward` leaves its budget.
