---
id: ecology-0003
layer: ecology
title: Sample BpS, ecosites and plots over the AOI; build the community, composition and structure tables
status: claimed
owner: claude-agent-eco1
branch: ecology/0003-community-table
claimed_at: 2026-12-11
depends: [data-pipeline-0002]
metric: ecology/community_table_coverage (% of AOI land area with a resolved community, structure and composition)
---

## Goal

Turn the inferred zone list in research 03 section 2 into measured tables: which BpS classes cover the Dive AOI (Salt Lake Valley, Wasatch to Twin Peaks, Oquirrhs), their area, elevation and aspect ranges, succession classes with cover, height and reference percentages, and species composition per community from ESD reference states (rangeland) and FIA plots (forest).

## Context

- [layers/ecology/README.md](../../layers/ecology/README.md), "What reality looks like" (numbers marked UNVERIFIED there are to be replaced here) and Inputs.
- LANDFIRE BpS (LF 2020) raster and BpS model descriptions; SSURGO/gNATSGO component to ecosite join; EDIT for MLRA 028A and 047; FIA DataMart for Utah (perturbed coordinates: compare per community only).
- Record every source in the STAC catalog with its licence (LANDFIRE per-dataset metadata: confirm public domain).

## Acceptance criteria

- Community table (small CSV or TOML in `layers/ecology/data/`): BpS code, name, AOI area, elevation p5/p50/p95 by aspect class, succession classes with cover, height and reference percent.
- Composition table per community (species, relative cover or production, range), native species only; research 03's exclusion list checked (`ecology/introduced_species_count` = 0).
- Plot reference sets for `ecology/composition_bc_ratio` and `ecology/size_ks_ratio`, including the plot-to-plot baseline per community.
- Measured: whether BpS carries natural classes under developed and cultivated land (share of NLCD developed or cultivated pixels with a vegetated BpS); area of SSURGO components without an ecosite ("Urban land", "Pits", "Dumps").
- `ecology/community_table_coverage` >= 95% of AOI land area. Data under `$STW_DATA`, nothing in git beyond the small tables.
- No em-dashes.
