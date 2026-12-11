---
id: clouds-0004
layer: clouds
title: "Weather snapshot: pick the default Natural Present day and ingest ERA5 cloud columns"
status: review
owner: claude-agent-clouds2
branch: worktree-agent-a0b5dc605308f77f1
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

## Result (claude-agent-clouds2, 2026-12-11)

- **Source:** Google ARCO-ERA5 public Zarr (`gs://gcp-public-data-arco-era5/ar/full_37-1h-0p25deg-chunk-1.zarr-v3`) over anonymous HTTPS; no CDS account exists and none was created. Licence CC BY 4.0 (CDS dataset pages); attribution is stored in every tile. Catalog: `pipeline/catalog/era5-arco-2012-06-25.json` (384 chunks, 9.86 GB, sha256 per file).
- **Selection** (`pipeline/clouds/select_day.py`, deterministic; inputs re-fetched byte-identical by `verify_selection.py`): 930 candidates, 311 pass the IQR and 1 sigma filters, 140 also have Wasatch low or mid cloud. Top 5: 2012-06-25 (0.0489), 2016-07-05 (0.0786), 1992-06-09 (0.1342), 2017-07-03 (0.1381), 2017-06-06 (0.1662). **Chosen: 2012-06-25**, 18 UTC path hour: Salt Lake tcc 0.207 (median 0.184), global 0.6291 (mean 0.6294 +- 0.0115), Wasatch mid cloud 0.22.
- **Tiles:** 24 files `$STW_DATA/derived/clouds/snapshots/era5-2012-06-25T{00..23}.stwc`, 38,414,880 B raw, 20.24 to 20.42 MB zstd (0.49 GB for the day). The spec's 50 / 15 MB guess was off because a column is 37 B (including an added land byte) and zstd gets 1.9x, not 3x.
- **Round trip:** decoded cover vs ERA5 lcc / mcc / hcc, worst hour: MAE 0.00074 / 0.00062 / 0.00050 (limit 0.01). Pass.
- **Baseline:** MODIS downloads need an Earthdata login, so ISCCP-H HGG (NCEI, public domain, 3-hourly, 1 deg) was used (`pipeline/clouds/baseline_isccp.py`). ERA5 tcc vs ISCCP over 8 times: bias -0.0017, r 0.636, RMSE 0.308; daily mean r 0.758. Worst over Antarctica (bias +0.17, r 0.21).
- **Natural Present:** IFS CY41R2 has no contrail parameterization and fixed droplet numbers (50 / 300 per cm^3 sea / land), so neither contrails nor ship tracks can appear in ERA5.
- **Bug caught on the way:** ARCO's time index 0 is 1900-01-01, not 1940; the first selection and download were 40 years early. `arco.time_index` now asserts against the store's time coordinate.
