---
id: data-pipeline-0005
layer: data-pipeline
title: Global GLO-90 baseline ingested and re-encoded within the disk budget
status: review
owner: claude-agent-pipe
branch: data-pipeline/0002-0005-chain
claimed_at: 2026-12-10
depends: [data-pipeline-0004]
metric: pipeline/global_bytes_gb
---

## Goal

Ingest Copernicus GLO-90 for all land (plus GEBCO for the ocean) into `stw.hpage/1` pages, resumable, and measure the real footprint.

## Context

ARCHITECTURE.md section 8 storage strategy. Measured 2026-12-10 by listing `s3://copernicus-dem-90m`: 26,475 DEM tiles, **71.1 GB** as distributed (185 GB with auxiliary layers). Terrain's disk budget is 60 GB in total, so the distributed form does not fit as-is; it has to be re-encoded (S4: LERC at 1 cm cut GLO-30 to about 0.5x of the distributed size, extrapolated, not measured for GLO-90).

## Acceptance criteria

- Download writes each tile to disk as it completes (`.part` then rename), records it in the catalog, and skips finished tiles on rerun. Check free space on `/data` first; abort below 20 GB free.
- `pipeline/global_bytes_gb` reported for the packaged pages; target <= 35 GB, leaving terrain's 60 GB budget room for GLO-30 regions and lidar.
- Sample check: 100 random pages decoded and compared with the source within one quantization step.
- Time to build reported. No em-dashes.
