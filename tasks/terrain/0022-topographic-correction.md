---
id: terrain-0022
layer: terrain
title: "Topographic illumination correction of the June HLS albedo (v4-june)"
status: review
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

## Result (2026-12-11)

- `tools/hls_topo.py`: per-granule sun (NOAA; azimuth matches STAC within 0.05 deg; June sun elevation 65 to 69 deg), lidar v4 level 18 normals, cast shadow, C-correction per community and band fitted on 2020 to 2022. Communities with no positive cos i slope are left uncorrected. SCS+C was tried first and reverted (experiments.jsonl).
- Held-out 2023, obs-weighted |corr(red, cos i)|: 0.087 -> 0.025. Barren 0.43 -> 0.06. Olympus barren red at cos i 0.3 to 0.5: 0.073 -> 0.177 (sunlit 0.185 -> 0.197).
- v4-june built with `build_albedo.py --season june --field v2 --hls --topo`; level 14 equal to v3-june (rms 0.0001). `AlbedoStore::SEASONS` prefers v4-june.
- Gates: Dive selects v1, orbit_shots_check exit 0; albedo tests and clippy pass (pod).
- Open: fall v1 is MODIS only, so there is nothing at 30 m to correct; needs a fall HLS fetch first (follow-up task).
