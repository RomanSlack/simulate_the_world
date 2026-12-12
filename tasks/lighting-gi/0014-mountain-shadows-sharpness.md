---
id: lighting-gi-0014
layer: lighting-gi
title: Mountain shadows from the valley feel off or not sharp enough; measure why, then fix
status: claimed
owner: claude-agent-shadow1
branch: lighting-gi/0014-mountain-shadows
claimed_at: 2026-12-12
depends: [lighting-gi-0010]
metric: owner-view shadow edge width (px, 10-90%) and boundary error (px) vs a CPU ray-cast reference with the 0.53 deg disc; shade/sun ratio on the range
---

## Goal

The owner says the shadows on the mountains in the Valley View owner view "feel off or not
sharp enough" (stand 40.701214,-111.858794,156, eye 2 m; 2012-06-25T21:00 UTC, also
2012-06-26T01:45 and 02:30 UTC). Find out why with measurements, then fix it inside the
budgets (ADR 0019 Valley View profile).

## Hypotheses (separated cheapest first, none assumed)

1. Cast-shadow edges: horizon pages (16 sectors) and the near march vs a CPU ray cast of the
   engine's own heights toward the real sun disc (0.53 deg). Edge width (px) and boundary
   position error (px).
2. Shade contrast: sunlit vs shaded radiance on the faces (sky and bounce fill), against
   the scorecard photos (vv001, vv009, vv014) under ADR 0035 conditions.
3. Relief shading at 10 to 25 km: normal prefiltering (ADR 0010) and the normal tiles
   flattening gully self-shading.
4. Anything else found (missing mid-range casters, tree shadows on slopes).

## Acceptance

- Each cause's share reported with numbers before any fix.
- Fix within the layer budgets; orbit_shots_check 6/6; vv014, vv001, vv009 scores not worse.
- Before/after crops of the owner view at 15:00 MDT and golden hour in the gallery.

## Notes

Cloud shadows on the ground belong to clouds-0016, not here.
