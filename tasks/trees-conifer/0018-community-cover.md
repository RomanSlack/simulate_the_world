---
id: trees-conifer-0018
layer: trees-conifer
title: "Per-community woody cover from terrain's June table; plausible gap ground; bare terrain on cliffs"
status: claimed
owner: claude-agent-forest1
branch: trees-conifer/0018-community-cover
claimed_at: 2026-12-11
depends: [trees-conifer-0017, terrain-0017]
metric: share of communities whose rule-4 gap reflectance leaves GAP_RANGE (target 0); owner-view gap colour
---

## Goal

Lead review of 1025/1026: the mean holds, but the gaps between stands are cream. Cover was wrong (ecology strata cover gave Gambel oak shrubland 0.38 of dark crowns). Set per-community cover from terrain-0017's June table so the gap ground the solve produces stays near the community's grass and shrub colour; conifers dark; add a check that fails when a solved gap leaves a plausible range.

## Done so far (2026-12-11)

- Linear NDVI cover (Gutman and Ignatov) is NOT usable: NDVI saturates, closed maple and conifer (NDVI 0.75 to 0.78) come out 0.9 to 0.95, and the solve then needs gaps of 0.4 to 1.4 reflectance. Kept as a cross-check (`cover_from_ndvi`).
- Cover is unmixed from the community's June median colour with the leaf-optics crowns (`unmix_cover`): the cover at which the reference gap equals the open mountain matrix (June median of Mountain Big Sagebrush steppe, 0.098/0.089/0.052). Mesic mixed conifer 0.54, maple 0.46 to 0.54, aspen 0.40 to 0.43, patchy oak 0.25, continuous oak 0.11, oak shrubland 0 (its median, red 0.120, is brighter than the matrix: mostly open ground).
- Check: `solved_gaps_stay_plausible_*` tests (4 fixed measured rows + the whole table when `$STW_DATA` has it) and a stderr warning at start-up; all 31 vegetated communities pass.
- Cliffs show bare terrain (albedo x Lambert) instead of the stand's gap ground.
- Fixed: `stand_radiance`'s clamped flag compared after the common factor (always true).

## Open

- Per-pixel gaps still read pink-tan at the owner view (1027): the solve runs on each pixel's albedo, and subtracting green crowns from a pixel whose own colour is not the community median leaves red-heavy ground. Next: unmix cover per pixel with the gap fixed at the matrix (per-community a(c) table at the reference, inverted in the shader), so gaps cannot leave the range anywhere.
- Read `light.sky_vis` (lighting-gi-0010) in the stand's sky terms once it is on main.
- Aspect 3 and edge 0.4: not adopted yet (decide after the per-pixel step).
