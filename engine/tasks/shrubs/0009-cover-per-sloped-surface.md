---
id: shrubs-0009
layer: shrubs
title: Give veg_view the cover per sloped surface
status: open
owner:
branch:
claimed_at:
depends: []
metric: shrubs/cover_on_slopes
---

## Goal

Pass `veg_view` the cover its contract asks for (materials README, "Shared shader and Rust module: `veg_aggregate`").

## Context

Found by reading `layers/shrubs/shaders/shrubs.slang` at 6d5471657. Nothing was rendered.

- The canopy share `s` is a map-view cover (the comment above `cover_at` says so, lidar and ecology both measure it that way). `cs = occ * c_in` comes from it without a slope term.
- The second call, `veg_view(clamp(cs, 1e-3, 0.995), form, -v, l, n, up)`, has the real slope normal `n`. There the function expects cover per unit of sloped surface: `veg_surface_cover(cover, dot(n, up))`.
- The first call (`at_ref`) describes level ground, so map-view cover is right there.
- `trees-conifer/stand` converts (`c_s = surface_cover(c_in, dot(n, up))`) for its statistics and its crown lattice.

Size by hand from the formula: at map-view cover 0.60 on a 35 degree slope the surface cover is 1 - 0.4^0.819 = 0.53, so shrubs now counts 22% too many crowns per surface area there (1 / 0.819). On level ground there is no error.

## Smallest fix

In the second call use `veg_surface_cover(cs, dot(n, up))`. First check whether the drawn crowns (`crown_radius_cells(c_in)` and the near plants in `src/near.rs`) count per sloped surface or per map area: if per surface they need the same conversion, or the statistics and the drawn crowns will disagree where they blend.

## Acceptance criteria

- On a 35 degree slope the cover seen along the surface normal matches 1 - (1 - c)^cos(slope) within 0.02, for the statistics and for the drawn crowns.
- Level ground is unchanged.
- vv009 and vv014 before and after. Openings on slopes will grow: `ZONE_CLOSE` and ADR 0122 were tuned by eye with today's cover and may need another look.
