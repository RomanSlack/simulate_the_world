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

## Amendment 1 (Accepted 2026-12-12, lead under owner delegation, on condition the tail length is sourced; done below): emergent clumps and drift tails

**Context.** Under snow, grass now emerges by clump (snow-ice-0004: a tuft shows when its leaves pass 1.4 depths, and smaller tufts are buried whole). Real emergent tufts also shape the snow around them. A tuft holds a small mound, and a tail drifts on its lee side. The tail is a smooth ridge, lit on one side and shaded on the other, several tuft heights long. Today the snow surface is the field's flat cover with micro-relief, and it knows nothing of the tufts. The tufts and the snow belong to two layers, so the tails need a contract.

**Proposal.**
1. **grass publishes `grass.emergent`.** This is a small planet-anchored grid in grass's anchor-local (east, north) frame, covering the explicit domain: 0.25 m cells over 50 m, so 200 x 200, Rgba16Float. It is written by `grass.place` from the clumps it already places. For each cell that holds an emergent tuft, the texel stores:
   - r, g: the tuft's offset in the cell (m);
   - b: its basal radius (m);
   - a: its emergent height above the snow surface (m; 0 where nothing emerges).

   It changes only when grass re-places (same cadence and anchor as today). Its anchor and cell size are published with it. Discrete decisions stay in grass (rule 3): snow-ice never re-derives grass placement.
2. **snow-ice reads it in `snow_ice.cover`**, inside the grid. Per pixel it looks up the 3 x 3 cells upwind and around, and adds two height fields to the snow surface's normal (shading only, no displacement):
   - a **mound**: a radial bump of height about 0.3 x the emergent height and radius about 2 basal radii;
   - a **tail**: an elongated ridge downwind of the tuft, length L = k_tail x emergent height, width about the tuft's diameter, with a smooth decay.
   
   It also adds a small cover gain on the tail, where the snow is deeper and fresher.

   The wind direction is the storm's measured mean wind: ASOS KSLC during the snowfall, stored in the snow field's meta.json by pipeline/snow. It is not the grass layer's prevailing wind. **Tail length, sourced range:** 0 to about 35 H.
   - Equilibrium lee drifts behind 50% porous fences 0.8 to 3.8 m tall are about 30 H long and 1.2 H deep (Tabler, Journal of Glaciology, Wyoming fence data). The design rule is 35 H (Tabler 2003, Controlling Blowing and Drifting Snow).
   - A tuft can fill to equilibrium in one storm. Storage capacity is Qc / H^2.2 = 3 + 4P + 44P^2 - 60P^3 t/m (Tabler's porosity form): 8.5 at P = 0.5, about 5.4 at a tuft's P of about 0.75. So a 20 cm tuft holds about 0.16 t/m, little against a storm's transport.
   - But a tuft is a narrow 3-D body that flow diverts around, and no measured tuft or bunchgrass drift was found.
   - **Pick:** 12 H, from the low part of the range, capped at 3 m. Peak tail depth 0.4 H, against 1.2 H for equilibrium fences. Both are assumptions to climb.
   - **Wind:** the storm's two transport-weighted modes from KSLC (pipeline/snow/storm_wind.py). For 2013-02-01: downwind 348 deg (share 0.46) and 110 deg (0.40); the storm blew from SSE and from NW.
3. **Rule 4.** Outside the grid there are no tails. Their mean shading effect is small at the 1 km field scale. The grid fades out with the explicit grass (5 to 40 m), so nothing steps.
4. **Cost.** A 200 x 200 texture (320 KB), written on re-place. In the snow pass, 9 texel loads per pixel inside the grid only, about 0.05 ms at 1080p (estimate, to be measured).

**Alternatives.**
- snow-ice re-derives the clumps from grass's hash: this duplicates discrete placement across layers, and every grass change silently breaks snow.
- grass draws the drifts as geometry: grass would own snow shading and the snow's micro-relief and sparkle.
- Skip the tails: the near field stays a uniform sheet between tufts.

**How we would know we were wrong.** In near views the tails read as repeated identical streaks (a pattern artefact), or the gain on the near-field texture term against references is under noise.
