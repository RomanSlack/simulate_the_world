---
id: terrain-0022
layer: terrain
title: "Topographic illumination correction of the June HLS albedo (v4-june)"
status: claimed
owner: claude-agent-colour2
branch: terrain/0022-topographic-correction
claimed_at: 2026-12-11
depends: [terrain-0017]
metric: residual correlation of corrected reflectance with cos i per community, held-out 2023 granules
---

## Goal

rock1 (geology-0001) found the v3-june HLS albedo is not topographically corrected. Quartzite cells read red 0.11 at cos i 0.3 to 0.5 against 0.18 at cos i above 0.85, so Olympus's west face is about 1.5x too dark in the data. rock1 carries a per-cell C-correction (C 0.462) as a stopgap.

## Work

- Per-granule sun geometry (overpass time, solar position), lidar v4 slope and aspect at level 18 (33 m).
- C-correction or SCS+C fitted per band and per community on 2020 to 2022 granules. Cast shadow masked from the lidar at each overpass sun.
- Apply per granule before the median composite. Keep the level 14 MODIS mean (rule 4). Publish as v4-june.

## Acceptance

- Per community, the held-out 2023 correlation of corrected reflectance with cos i is near 0 (report before and after).
- Olympus quartzite red albedo at low and high cos i agree.
- orbit_shots_check passes, the Dive is unchanged without a date, and rock1 is told so it can drop its k.
