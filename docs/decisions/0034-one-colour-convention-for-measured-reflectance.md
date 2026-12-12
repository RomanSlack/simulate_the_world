# ADR 0034: One colour convention for measured reflectance (spectrum to Rec.709)

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** `ocean`, `water-lakes`, `terrain` (albedo), `materials` (ADR 0018), `camera-optics` (as the consumer of linear Rec.709), bench colour metrics

## Context

Two conventions turn measured reflectance into the engine's linear Rec.709 channels:

- **Colorimetric** (`ocean`, `stw_ocean::bio::band_effective`): integrate a reflectance spectrum against the Rec.709 colour-matching responses under the TSIS solar spectrum. This is what a camera or the eye sees, up to the camera's own response.
- **Band as channel** (`terrain` albedo, ADR 0016; `water-lakes` since water-lakes-0009): use satellite bands directly as R, G, B (MODIS bands 1 / 4 / 3, nominal 630 / 550 / 445 nm; for lakes Landsat OLI B4 / B3 / B2). This needs no spectrum, which is why terrain uses it: MODIS and HLS give only band reflectances.

They disagree where spectra are steep. Measured on the five lake IOP sets (`layers/water-lakes/iop_spectra.json`, fitted to Landsat and HLS), colorimetric over band-as-channel (OLI bands): **red 1.20 to 1.44, green 0.93 to 1.07, blue 0.59 to 0.80** (GSL open water 1.20 / 1.07 / 0.80; turbid Utah Lake 1.31 / 0.96 / 0.75). Point values at the land's nominal 630 / 550 / 445 nm sit close to colorimetric for these spectra (within 10% in red and blue), so most of the gap comes from OLI B4 (636 to 673 nm) sampling deeper red, where water absorbs. For land (smooth soil and leaf spectra) the gap is not measured yet.

water-lakes-0009 moved lakes to band-as-channel so a lake and its shore read satellite colour the same way. (Its first note put the gap at "up to 3x in red"; that compared an older, since-refitted IOP set against the reference and mixed model error into the convention gap. 1.2 to 1.45x is the measured convention gap.) The result is consistent but not colorimetric, and the owner judges realism against photographs (Valley View, Olympus vv014), which are close to colorimetric.

## Decision

1. **Colorimetric is the reference convention.** Linear Rec.709 in `color.hdr` means the colour-matching integral of the surface's spectrum under the actual light (ADR 0013 observer). Bench colour metrics compare in that convention.
2. **Layers with a spectral model render colorimetrically.** `ocean` already does. `water-lakes` returns to `band_effective` over its fitted IOP spectra once step 3 has measured land; until then it stays band-as-channel so water and shore agree (interim, labelled in its README).
3. **Band-only data gets a measured conversion.** `terrain` (and `materials` when it lands) converts band albedo to colorimetric with a per-community (or per-material) 3x3 matrix fitted on spectral libraries (USGS splib07 and ECOSTRESS: soils, rock, dry and green vegetation, snow) passed through the MODIS and OLI band responses. The matrix and its residual go into terrain's README; where the residual is under 3% per channel the identity stays.
4. **Satellite colour references are converted the same way.** A band reference (Landsat, HLS) becomes colorimetric through the layer's fitted spectrum (lakes: the IOP model fitted to those bands) or the step 3 matrix, never by renaming bands.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Band-as-channel everywhere (status quo for land and lakes) | No spectra needed, but wrong by 20 to 45% in red and blue for water, unmeasured for land, and not what a photo records; the photo-matched goals would chase a convention error. |
| Colorimetric for water only, leave land as is | Water and shore would use different conventions; a lake edge would show the gap as a colour step. Acceptable only after step 3 shows land's gap is small. |
| Spectral rendering (more than 3 channels) | Solves it at the root but costs bandwidth and every shader; not justified until 3-channel error is measured to matter after this ADR. |

## Consequences

- `terrain` gains a small offline fit (spectral libraries are public measurements, allowed by rule 1 as data) and a 3x3 per community at page build; no runtime cost.
- `water-lakes` switches back to `band_effective` after step 3 (one line plus refits of `lakes.colour_err` in the new convention).
- Colour metrics (`terrain/albedo_err`, `lakes.colour_err`, ocean's) must state their convention; old numbers stay comparable only within their convention.

## How we would know we were wrong

- Step 3 finds the land residual under 3% per channel for every community: then band-as-channel is fine for land, and only water needs the colorimetric path (the second alternative becomes the decision).
- Photo-matched colour (vv014 water-class and land patches, through camera-optics' camera response) gets worse after the switch: then the camera response, not the convention, dominates, and this ADR's priority drops.
