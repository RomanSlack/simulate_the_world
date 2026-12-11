---
id: ecology-0004
layer: ecology
title: Natural-analog reflectance reference set (MODIS NBAR, Landsat C2 L2) with public and held-out regions
status: open
owner:
branch:
claimed_at:
depends: [ecology-0003, data-pipeline-0007]
metric: ecology/reflectance_err baseline of a flat per-BpS colour placeholder
---

## Goal

Build the evaluation references that `ecology/reflectance_err`, `ecology/reflectance_hist_emd` and `ecology/phenology_doy_err` need, and score a trivial placeholder against them so later work has a baseline.

## Context

- [layers/ecology/README.md](../../layers/ecology/README.md), "Validation against measured reflectance".
- Analog rule: never developed or cultivated in Annual NLCD 1985 to 2020; LANDFIRE EVT native and consistent with BpS; no invasive annual grass or exotic classes; outside MTBS perimeters of the previous 10 years. Stratify by community, EVC/EVH class, elevation band, aspect.
- Sources: MCD43A4 v6.1 NBAR and MCD43A1 (2000 to 2020), MOD13Q1 (phenology), Landsat C2 L2 (1991 to 2020) July to August snow-free composites. Evaluation only: under `bench/references/` (protected), never read by the engine.

## Acceptance criteria

- Per-community reference statistics (median, quartiles, histogram) in R, G, B and NIR at 500 m (MODIS) and 30 m (Landsat), plus seasonal NDVI curves.
- Region-level split into public and held-out sets; held-out results visible to agents only as pass or fail.
- Band-mapping error measured once: render-RGB-equivalent vs MODIS bands 3, 4, 1, computed from USGS splib07 spectra of leaves, dry grass and soils.
- Baselines scored and logged in `layers/ecology/experiments.jsonl`: one flat colour per BpS (fitted on the public set, scored on held-out) and a "BpS colour from literature albedo" placeholder.
- Each downloaded scene or tile is written to disk as it arrives, and a rerun skips what is saved.
- No em-dashes.
