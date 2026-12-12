---
id: terrain-0011
layer: terrain
title: Land surface colour from measured data (terrain is grey-beige everywhere today)
status: review
owner: claude-agent-colour1
branch: terrain/0011-land-surface-colour
claimed_at: 2026-12-11
depends: [terrain-0004, ecology-0005]
metric: terrain/albedo_err vs MODIS MCD43A3 (RMSE per band, held-out tiles) and atmosphere ground albedo supply (ADR 0016)
---

## Goal

Every continent seen from orbit is flat grey and the valley is uniform beige. Give terrain a measured diffuse albedo (linear Rec.709 at 630/550/445 nm per ADR 0016) from public measured data, so orbit, valley and slope views have the right colours, and supply the regional mean to the atmosphere (ADR 0016 decision 5).

## Approach (first try)

1. Data (data-pipeline, pod downloads directly; licence must allow commercial use, record it): MODIS MCD43A3 white-sky albedo, snow-free climatology (NASA LP DAAC, public domain) for the globe at 500 m; for the AOI, ESA WorldCover 10 m (CC BY 4.0) classes and ecology-0005's community field to refine below 500 m with per-class albedo whose area mean is forced to match MODIS (scale consistency, AGENTS.md rule 4).
2. Bake albedo into terrain pages alongside height (a new channel or sibling pages), mip-consistent.
3. Shade terrain with it in terrain.draw_forward; expose the regional mean for the atmosphere's `SkyFrameInput::ground_albedo`.

## Acceptance

- Albedo pages for the globe (coarse) and the AOI (fine); band RMSE vs MODIS on held-out tiles reported.
- Mean of finer levels equals the coarser level within 1% (pyramid rule).
- Live engine stills along the whole Dive (apps/stw) before/after, checked by eye and by `layers/atmosphere/tools/orbit_shots_check.py`; no regressions.
- Terrain pass timing change on the L40S reported (budget 1.2 ms group).
- If apps/stw needs a change, keep it minimal and say so in the report (no other agent is editing apps/stw right now).

## Result (claude-agent-colour1, 2026-12-11)

- Data: MODIS MCD43A4 v6.1 NBAR (not MCD43A3: Earthdata login), Planetary Computer, public domain; catalog item `modis-mcd43a4-061-fall-2019-2023`. AOI refinement from the ecology-0005 community field and NLCD 2021 (public domain); WorldCover not used (present-day land cover).
- Pages v1: levels 6 to 18, pyramid max 0.12% relative. Community model held-out RMSE 0.022 / 0.017 / 0.012 (constant 0.043 / 0.034 / 0.024); 2023 vs 2019 to 2022 at level 14: 0.019 / 0.016 / 0.016.
- Live stills before/after: gallery 883; `orbit_shots_check.py` passes. Terrain group on the L40S: p99 0.61 to 0.68 ms (+0.07, budget 1.2).
