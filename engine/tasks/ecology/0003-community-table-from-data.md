---
id: ecology-0003
layer: ecology
title: Sample BpS, ecosites and plots over the AOI; build the community, composition and structure tables
status: done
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

## Status (2026-12-11, claude-agent-eco1)

All criteria met; numbers in `layers/ecology/README.md` (Log, Metrics) and `layers/ecology/experiments.jsonl`.
- Coverage 100.0% (unresolved 0.01 km^2), introduced species 0, 57 communities, 203 succession classes, 4,210 composition rows (343 native taxa), baselines for 15 communities.
- NLCD developed or cultivated 862.6 km^2, 99.41% with a vegetated BpS. SSURGO no-ecosite 828.5 km^2 (164.7 human-made, 216 rock outcrop / rock land).
- Deviations: EDIT and USDA PLANTS returned 503 all day, so ESD composition comes from SSURGO `coeplants.rangeprod` and nativity from the FIA copy of PLANTS, WCVP v16 (CC BY 3.0) and AIM flags. LANDFIRE BpS is LF2016 Remap (identical to LF2020/LF2023 BpS). GEDI not used for `size_ks_ratio` yet (FIA only).
- Open: held-out plot sets are small (2 to 8 plots in several communities); FIA purity median 0.29; nativity ties (PUFA, SYOR) dropped; AIM plots carry a median 44% introduced cover (present-analog bias).

## Lead decisions (2026-12-11)

- Accepted. The 748 KB of tables in layers/ecology/data is fine (text, under 1 MB); the full composition stays under $STW_DATA.
- The five product types added to pipeline/catalog are accepted by the lead for data-pipeline.
- Kew WCVP is CC BY 3.0: keep the attribution in the manifest and the ecology README references.
- No alpine turf, playa or marsh BpS in the AOI: data wins. ecology-0005 must not invent communities LANDFIRE does not map. The Dive landing point moves to where the community table has real graminoid cover (a montane or subalpine grassland or meadow class); choosing it is a follow-up for flight-camera and bench paths, with S13 meadow work re-targeted to that community.
