# ADR 0038: Snow on the ground for the conifer stand and grass (`snow_ice.ground`)

**Status:** Proposed (number provisional; renumber at merge if taken)
**Date:** 2026-12-12
**Affects:** `snow-ice` (new output), `trees-conifer` stand (new input), `grass` (new input), `apps/stw` resolve

## Context

snow-ice-0002 (owner request: the Valley View scene after a 1 ft snowfall, gallery 1450 to 1457) found that `--forest` hides the snow on the Wasatch. The stand (`trees_conifer.stand`) solves its ground reflectance from terrain's snow-free albedo (`app.surface_ldr`, rule-4 pin to the summer or fall albedo set) and the resolve lerps it over the ground by its weight. The snow that `snow_ice.cover` mixed into the ground is therefore replaced on every forested or shrubby pixel. In the owner view at sunset, bench/snow `dark_share` on the range band is 0.25 with `--forest` against 0.02 without. Reference photos after fresh snow show white ground between dark crowns, and snow on the crowns for a day or two after the storm (Hedstrom and Pomeroy 1998: up to 30 to 60% of a storm's snowfall intercepted, then shed or sublimated within days).

Grass has the same problem: blades are drawn over 28 cm of snow (gallery 1450, last row). Bunchgrasses in the valley are 20 to 60 cm tall, so most are buried by 30 cm of new snow.

Neither layer can see snow today. `snow_ice.surface` holds lit radiance and cover only: no depth, no albedo, and no cover before canopy hiding.

## Decision

1. snow-ice publishes a per-pixel **`snow_ice.ground`** (Rgba8Unorm or Rgba16Float, render size), written by the same `snow_ice.cover` pass:
   - r: ground snow cover before canopy hiding (sub-data refined, shedding applied)
   - g: snow albedo, green channel (the age curve; r and b follow from `stw_snow_ice::albedo`)
   - b: depth, metres / 4, from the SNODAS field (later with the procedural redistribution)
   - a: fresh-interception share for crowns, 0 to 1. It is 1 when there was at least 3 mm SWE of snowfall within 2 days in cold snow (SNODAS snowpack temperature under 271 K), and it decays over 2 days (interception unloading).
2. The **stand** reads it. Its ground reflectance between and under crowns becomes `lerp(rho_ground, a_snow, r)`. Its crown reflectance becomes `lerp(rho_crown, a_snow, k_load a)`, with `k_load` from the stand's own crown model (the share of crown area that faces up). The rule-4 pin stays on the snow-free terrain albedo for the snow-free part only. The stand owns this maths; snow-ice only supplies the fields.
3. **Grass** reads depth: its blade coverage scales by the unburied share of blade height, `saturate(1 - depth / h)` with h from its species table.
4. The resolve stops adding snow under the stand weight (the stand carries it) and keeps the snow part apart from materials' soil detail (snow-ice-0002, already on the branch).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| The resolve mixes snow over the stand by snow-ice's MODIS-fitted visible cover | Quick, but crowns would go grey-white uniformly: no dark trunks or crowns, no snow-loaded crowns. The fit is for nadir; oblique views see more crown |
| The stand reads `snow_ice.surface` (lit radiance) | Mixes lighting into an albedo input; the stand would have to undo terrain's Lambert weights |
| A planet-fixed per-cell snow texture (the README's proposed CPU contract) | Needed for the materials PVT cache later; per pixel is what the stand and grass consume today |

## Consequences

- The `snow_ice.cover` pass writes a second target: about +4 to 8 MB of VRAM at 1080p and a few us.
- The stand gets one more texture read. Its `--forest` look in winter now depends on the snow field's date (ADR 0020).
- bench/snow `dark_share` and `sun_shade` on forested ranges become comparable with photos (photo range bands: dark_share 0.0 to 0.34, shade_blue 1.3 to 2.1).

## How we would know we were wrong

- With the stand reading snow, the range band's `dark_share` still sits far outside the photos' range at matched light: then crowns, not ground, decide the look, and the interception model is what matters.
- Rule 4: from 10 km and more, the mean of a snowy forest pixel disagrees with a MODIS winter albedo of the same cell by more than about 0.05.
