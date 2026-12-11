---
id: clouds-0004
layer: clouds
title: "Weather snapshot: pick the default Natural Present day and ingest ERA5 cloud columns"
status: claimed
owner: claude-agent-clouds2
branch:
claimed_at: 2026-12-10
depends: [clouds-0001]
metric: clouds.cover_vs_source (source side), clouds.cover_vs_modis (baseline)
---

## Goal

Two deliverables:
- `stw.clouds.snapshot/1` tiles for the default weather day, built from ERA5, with the day chosen by a deterministic script;
- the ERA5-vs-MODIS baseline that sets the target for `clouds.cover_vs_modis`.

## Context

See the spec's Decision 1 and the snapshot format in its Inputs section. Follow the pipeline conventions in ARCHITECTURE.md section 8: a catalog entry with licence and checksum, a raw store in `$STW_DATA/raw`, and only `open`-profile sources. ERA5 is CC BY 4.0 under ECMWF's access conditions; confirm this and record the exact licence text and attribution in the catalog. If ERA5 access fails, fall back to MERRA-2.

## Acceptance criteria

- **Selection script:** implements the spec's ranking:
  - a date in 1991 to 2020, within 15 days of 21 June;
  - Salt Lake area cloud fraction inside the climatological IQR;
  - low or mid cloud over the Wasatch at 18:00 UTC;
  - global cloud fraction within 1 sigma of the monthly mean.

  It prints the top 5 candidates with their scores, and the result is reproducible from the inputs.
- **Tiles:** 24 hourly snapshots for the chosen day, in the spec's format: 1440 x 721 columns with low/mid/high cover, base, top, in-cloud water path, phase, and layer winds. Report the size per snapshot (the spec estimates about 50 MB raw, 15 MB compressed).
- **Round-trip check:** cover decoded from the tiles matches ERA5's own `lcc`, `mcc`, `hcc` fields with mean absolute error <= 0.01.
- **Baseline:** ERA5 cloud fraction vs MODIS MOD08_D3 and MYD08_D3 on that day, at matching local times, on a 1 deg grid. Record bias and correlation as the target for `clouds.cover_vs_modis`.
- **Natural Present check:** find out whether contrails or ship tracks can appear in ERA5 cloud fields (the caveat in the spec), and record the answer.
- No data in git; no em-dashes.
