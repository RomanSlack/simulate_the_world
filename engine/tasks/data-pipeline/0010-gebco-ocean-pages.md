---
id: data-pipeline-0010
layer: data-pipeline
title: GEBCO ocean pages merged under the GLO-90 land pyramid
status: open
owner:
branch:
claimed_at:
depends: [data-pipeline-0005]
metric: pipeline/global_bytes_gb
---

## Goal

Fill the no-data cells of the global GLO-90 build (`$STW_DATA/builds/glo90-global`, ocean and the tiles the producer withholds) with GEBCO 2026 bathymetry (15 arc-seconds, about 460 m), so B0 has a seafloor and coastal pages have no holes, and rebuild the affected pyramid pages.

## Context

`data-pipeline-0005` built land only: GLO-90 tiles exist for land, ocean is absent from the bucket (and GLO-90 itself writes 0.0 over sea inside coastal tiles, which is height 0 above EGM2008, not a seafloor). Armenia and Azerbaijan are withheld by the producer and are no data today. Pages are `stw.hpage/1` with u16 65535 = no data (pipeline/README.md, Outputs).

## Acceptance criteria

- GEBCO 2026 catalogued (licence, datum record: GEBCO heights are relative to mean sea level, treat as EGM2008 orthometric unless the documentation says otherwise, and record the document).
- Sample level: GEBCO at its own level by the sample level rule (about level 14), pyramided; at levels where GLO-90 exists the GLO-90 value wins on land; coastline rule written down (GLO-90 0.0 sea cells replaced by GEBCO).
- `pipeline/pyramid_consistency_err` <= 1 step and border bit-equality on the merged build; `pipeline/global_bytes_gb` reported (the GLO-90 land build measured is the baseline).
- Withheld land (Armenia, Azerbaijan) filled from GEBCO's land model or another open DEM and flagged in the provenance page. No em-dashes.
