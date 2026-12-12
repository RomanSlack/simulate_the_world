---
id: data-pipeline-0013
layer: data-pipeline
title: Canopy reflectance of Gambel oak, bigtooth maple and mountain mahogany from NEON AOP over Red Butte Canyon
status: claimed
owner: claude-agent-rock1
branch: shrubs/0001-layer-spec
claimed_at: 2026-12-12
depends: []
metric: shrubs/canopy_brf_err (the measured target it provides)
---

## Goal

The foothill shrubs' canopy reflectance is unpublished for Gambel oak, bigtooth maple and curl-leaf mountain mahogany. Measure it from NEON's airborne imaging spectrometer over Red Butte Canyon (REDB, Gambel oak dominated), per community, in Sentinel-2 bands, as the target for shrubs-0005.

## Source and access

- DP3.30006.002 (bidirectional reflectance mosaic, 1 km tiles, 1 m, 426 bands, CC0, provisional), REDB flight 2026-07 (visit 6, leaf-on). DP3.30015.001 canopy height tiles from the same visit.
- The NEON data API (`/api/v0/data/...`) returned 403 without a token on 2026-12-12, from both the desktop and the pod, whatever the user agent. The products API works. Tiles are readable from NEON's public bucket by their documented path (`neon-aop-provisional-products/2026/FullSite/D15/2026_REDB_6/L3/...`). Listing is not public, so each path is checked with HEAD.
- Communities come from LANDFIRE LF2016 BpS (`$STW_DATA/derived/ecology/aoi/bps.tif`). This is potential vegetation: it maps much of the canyon's oak as maple ravine woodland, so the oak and maple thicket is also reported as one class.

## Method

`pipeline/studies/neon_redb_canopy.py`:
- `plan` ranks the 1 km tiles within 6 km of REDB by community share and keeps 8 tiles (5.0 GB).
- `extract` streams each tile to /dev/shm, reduces it, and appends one json line per tile to `$STW_DATA/studies/neon_redb/canopy.jsonl`, skipping tiles already there. It then deletes the tile.
- Canopy pixels are those in the community with CHM in the community's height range and NDVI >= 0.6.
- Reported per community: Sentinel-2 band means (B2, B3, B4, B8) over all canopy pixels (canopy level, with the crowns' own shadows) and over sunlit pixels (NIR above the median), with p10 and p90.
- Pod time estimate: about 10 to 20 minutes (download 5 GB, read about 90 of 426 bands per tile).

## Acceptance criteria

- Per-community band means with pixel counts, tile list and flight geometry, recorded in `layers/shrubs/README.md` with the source and licence.
- Caveat stated: community from potential vegetation, not species-verified crowns. A species-verified follow-up would use NEON's woody vegetation structure plots if REDB has any, or hand-picked crowns on the RGB mosaic.
