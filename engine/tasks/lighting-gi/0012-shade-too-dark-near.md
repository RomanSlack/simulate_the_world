---
id: lighting-gi-0012
layer: lighting-gi
title: Shaded terrain at eye height reads navy-black; measure shade/sun against sky diffuse and terrain bounce
status: claimed
owner: claude-agent-rock1
branch: geology/0001-rock-exposure
claimed_at: 2026-12-12
depends: [lighting-gi-0004, lighting-gi-0010]
metric: near shade/sun radiance ratio (target 0.15 to 0.25 at 2,000 m, canyon shade grey-brown)
---

## Goal

forest1's eye-height shots (gallery 2026-12-12/1096, trees-conifer/0020-near-conifers, right
panels, stand 40.6632,-111.7716 heading 0) show shaded terrain as deep navy-black. Shade there
is lit by the sky alone, with too little bounce from the sunlit slopes opposite and from the
canopy. Real canyon shade at 2,000 m is grey-brown, about 15 to 25% of sunlit (lead,
2026-12-12).

## Acceptance

- Measure shade/sun radiance ratios at 3 or more close views (including the 1096 stand) in the
  live engine, per channel (blue cast shows as b/r).
- Reference: libRadtran diffuse/direct ratio for the scene's sun and AOD, plus a terrain-bounce
  estimate (sunlit opposite slopes x their albedo x view factor of the terrain above the
  horizon).
- If the engine is below the reference, fix it (bounce term in sky_term_factor or a terrain
  irradiance term), with before/after numbers and stills in the gallery.
- vv014 score and orbit_shots_check do not regress.

## Notes

Logged by claude-agent-rock1 at the lead's request; queued after the quartzite material
(geology-0001).
