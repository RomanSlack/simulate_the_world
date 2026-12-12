---
id: trees-conifer-0026
layer: trees-conifer
title: Stand crown density per horizontal area on slopes (cover per surface area, c_s = 1 - (1 - c)^cos)
status: claimed
owner: claude-agent-forest1
branch: trees-conifer/0026-slope-density
claimed_at: 2026-12-12
depends: [trees-conifer-0015]
metric: crowns per horizontal m2 independent of slope (test); vv014 class 1 on-screen crown fraction; mean radiance unchanged (view-mean factor)
---

## Goal

The stand's cover comes from satellite albedo, so it is per map-view (horizontal) area. The crown lattice keeps a crown per 4 m cell of *surface* (a lattice point within half a cell of the surface plane, hash < pe), and `stand_fractions` takes the cover per surface as well. A slope of cos θ therefore carried 1 / cos θ too many crowns: 1.4x at 45 deg, 2x at 60 deg. Found by rock1 (suspect 3) while diagnosing the carpet of crowns on the vv014 west face (gallery 1103).

## Fix

Convert once where the stand draws at the current geometry: c_s = 1 - (1 - c)^cos θ (Boolean model, intensity scaled by cos), cos = n . up floored at 0.2 like the fractions' ndz. The statistics (`stand_fractions` now), the lattice density (lam, pe) and the membership threshold take c_s; the level reference (albedo solve) keeps c. CPU twin `surface_cover`, used in `stand_radiance`.

The view-mean factor (rule 4 at the current geometry, bounds 0.25 to 4) keeps the mean radiance, so the change moves the count and the crown/ground contrast, not the mean.

## Acceptance

- Test: -ln(1 - c_s) / cos = -ln(1 - c) for 30 to 60 deg; c_s = c on level ground.
- Owner view, vv014 and a forested slope A/B (live engine), orbit_shots_check passes.
- vv014 crop scores and mean luminance of forested slopes within noise of before (the mean is pinned).
