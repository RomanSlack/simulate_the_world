---
id: terrain-0033
layer: terrain
title: June albedo, restore open-to-thicket contrast by un-mixing HLS with lidar cover (NEON-calibrated end members)
status: open
owner:
branch:
claimed_at:
depends: [terrain-0022, data-pipeline-0013]
metric: open-to-thicket contrast of v5-june against NEON REDB (neon_psf_check.py, HLS-like blur sigma 15 m); level-14 means unchanged
---

## Goal

v4-june keeps only 66 to 74% of the open-to-thicket contrast that NEON REDB shows after blurring NEON to what HLS can resolve (30 m box plus a 15 m Gaussian). From the valley this reads as uniform green instead of tan slopes with dark oak and maple patches (vv001, vv003, vv009). Restore the contrast at the level-18 cells in the albedo build, keeping every level-14 mean (MODIS) as now.

## Evidence (2026-12-12, claude-agent-rock1, `pipeline/studies/neon_psf_check.py`, 5,303 cells over Red Butte, cover from NEON CHM >= 2 m; open cells have cover under 0.2, thicket cells over 0.5)

| | open R / G / B | thicket R / G / B | open - thicket |
|---|---|---|---|
| NEON, 1 m to cell | 0.071 / 0.078 / 0.043 | 0.029 / 0.054 / 0.023 | 0.042 / 0.024 / 0.020 |
| NEON, HLS-like blur (sigma 15 m) | 0.067 / 0.076 / 0.041 | 0.030 / 0.055 / 0.023 | 0.037 / 0.021 / 0.018 |
| HLS June composite (raw) | 0.065 / 0.078 / 0.042 | 0.038 / 0.064 / 0.029 | 0.028 / 0.014 / 0.013 |
| v4-june | 0.067 / 0.081 / 0.038 | 0.041 / 0.067 / 0.026 | 0.027 / 0.014 / 0.012 |

- The loss is not resolution. The blur explains about a quarter of the loss (NEON contrast falls 11 to 12%). Even an excessive blur (sigma 25 m) leaves HLS at 71 to 80% of NEON.
- The loss is not the build's processing: v4's contrast equals raw HLS's, because the per-band MODIS gain scales both ends.
- The loss is in HLS's radiometry. HLS = 0.55 to 0.70 x NEON + 0.015 to 0.035 per band (r 0.77 to 0.91). A slope under 1 with a positive intercept is the signature of a residual additive term (atmospheric path or adjacency from the bright valley) over dark targets, not of blur.

## Method (proposal)

- Per level-18 cell, albedo = c x A_thicket + (1 - c) x A_open.
  - c is lidar canopy cover (3 m plus).
  - A_thicket and A_open are end members per community, with shapes from NEON: thicket 0.029 / 0.054 / 0.023 and open 0.071 / 0.078 / 0.043 at sun zenith 37 deg.
  - The end members are scaled so each level-14 cell keeps its MODIS mean exactly (the existing ratio field).
- Where lidar cover is missing, keep HLS. Feather across the edge so no seam shows (rule 4).

## Dependency

Lidar cover is needed for every level-18 cell of the lower slopes, not only for geology's rock cells. data-pipeline-0012's lidar_canopy v2 covers only the 77,875 front rock cells. The 2013 EPT stops near -111.75 and the 2023 USFS collection fills the east. A data-pipeline task for all cells in the visible front, 1,400 to 2,600 m, is a prerequisite.

## Acceptance

- neon_psf_check.py run against v5-june: open-to-thicket contrast within 10% of blurred NEON (sigma 15 m), all bands. Held out: fit the end members on half of the NEON tiles and score on the other half.
- Every level-14 mean unchanged within 0.001 (pyramid_check).
- Owner view and vv014 A/B in the gallery. The lower slopes should read tan with dark patches. Compare with forest1's vv009 and vv001 score when it exists.

## Not in scope: the 18 to 19% brightness excess

The decomposition is below. The excess is mostly sun-angle normalisation, not a build error, so it belongs to the directional (phase) term of the shrubs and conifer far-field materials, not here.
