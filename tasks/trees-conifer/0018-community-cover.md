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

## Per-pixel cover (2026-12-11, later)

- Cover is now unmixed per pixel from the pixel's own albedo (per-community 16-entry table at the reference, gap fixed at the matrix; cover 0 where the pixel is brighter, so the residual stays in the ground). Clump octaves above 32 m are masked where cover is per pixel: the measured 30 m map is the pattern there.
- Crowns anchored on closed communities (mesic conifer for needle-leaf, maple for broadleaf, a closed community on itself): closed maple reads lighter and yellower than closed conifer. An exact per-channel fit was rejected (crown g/r 12).
- Owner view: no pink-tan gaps (gallery 1029); forest-pixel ratio 0.88/0.93/0.96.
- vv014 at the solved pose on v4: lower slopes continuous green; mean 0.80/0.81/0.87 of no-forest. Split: the stand's bare-terrain estimate is 7% below the resolved terrain (debug 8), explicit crowns about 5% below their statistics, the rest clumps and aspect.

## Open (old)

- (done) Per-pixel gaps.
- vv014 mean: fix the stand's terrain estimate (debug 8, 7%) and the explicit-crown expectation (5%).
- Read `light.sky_vis` (lighting-gi-0010) in the stand's sky terms once it is on main.
- Aspect 3 and edge 0.4: not adopted yet (decide after the per-pixel step).
