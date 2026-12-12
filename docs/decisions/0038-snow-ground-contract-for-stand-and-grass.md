# ADR 0038: Snow on the ground for the conifer stand and grass (`snow_ice.ground`)

**Status:** Accepted (2026-12-12, lead under owner delegation; review points from forest1, trees-conifer, folded in)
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
2. The **stand** reads it (forest1 owns the maths). It solves and pins the ground snow-free, as today, to the June albedo, never to a MODIS winter albedo: that already contains the snow and would count it twice. Then it applies `lerp(rho_g, a_snow, r)` to every ground term (lit gap, shaded gap, fill), so the pin cannot scale the snow away. Rock gaps in stand-on-rock cells take the same lerp.
   - **Crown load:** `lerp(rho_crown, a_snow, k_load a)` with `k_load` = the share of crown surface facing up as seen, about 0.5 from the stand's sphere geometry. This is the first route. The measured route (Hedstrom and Pomeroy 1998: storm SWE with crown LAI) needs the storm's snowfall SWE, which `pipeline/snow` can add to the field later.
3. **Canopy hiding lives in one place (rule 4).** Where the stand draws, it hides ground snow with its own crowns, from `r` (before hiding). Where the stand does not draw (beyond its fade, cliffs, outside its weight), `snow_ice.surface` hides snow with the MODIS-fitted `1 - k canopy`. The step at the stand's fade is measured: the mean of the stand pixel and of the snow-ice pixel over the fade band must agree within 0.02. If not, `k` is refitted to the stand's gap fraction (ecology's `canopy_gap_fraction` once it exists).
4. **Leaf-off.** The world date (ADR 0020, `--utc`) is part of the contract. Broadleaf communities (aspen, maple, Gambel oak, riparian) are leaf-off from about mid-October to May: stems only, cover about 0.1 to 0.2. The stand derives this from the date and its community form table, so snow shows through deciduous slopes. `trees-broadleaf` needs the same for its explicit trees (open task).
5. **Grass** reads depth: blade parts below the snow surface are not drawn. A first cut uses the field depth at the camera (1 km data, 50 m grass domain). Per-blade depth with drift tails behind clumps comes later.
6. Once the stand reads `snow_ice.ground`, the resolve stops adding snow under the stand weight (the stand carries it). The resolve already keeps the snow part apart from materials' soil detail (snow-ice-0002).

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
