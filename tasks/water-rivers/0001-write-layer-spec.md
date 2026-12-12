---
id: water-rivers-0001
layer: water-rivers
title: Research flowing water, write the layer spec (reach M1), build the Salt Lake stream network
status: claimed
owner: claude-agent-rivers
branch: water-rivers/0001-spec-and-network
claimed_at: 2026-12-12
depends: []
metric: maturity/water-rivers (M0 to M1); rivers.network_match_m (stream network vs NHD)
---

## Goal

Owner request (2026-12-12): flowing water, "hyper optimized and researched". Take `water-rivers` from M0 to M1 and give it measured data to build M2 on.

1. Research note `docs/research/10-flowing-water.md` (sourced, numbers over adjectives): where streams are (NHDPlus HR vs flow accumulation on 3DEP, reconciled with the un-humaned terrain of ADR 0004), how wide and deep (hydraulic geometry from USGS gauges, late-June discharge), what they look like at every distance, and how real-time engines render flowing water best and cheapest (flow maps, riffles from slope and Froude number, reflections, foam), with costs and ADR 0010 prefiltering.
2. `layers/water-rivers/README.md` from the template (contracts, budget slice proposal), M2 task files, proposed ADRs for contracts that touch `terrain`, `ecology`, `water-lakes`; a recommendation on whether `water-flow` stays a separate layer.
3. Stream network product for the Salt Lake region under `$STW_DATA/derived/water-rivers/`, validated against NHD and gauges.

## Acceptance criteria

- Every template section filled; "What reality looks like" carries cited numbers (gauge discharge, widths, depths, slopes, velocities).
- Representation table covers B1 to B4 with handoffs.
- Outputs contract concrete enough to code against.
- Budget slice fits ARCHITECTURE section 6 (or argues a change).
- At least 3 metrics, at least one physics or data-accuracy test.
- 3 to 8 M2 task files.
- Network product: centrelines with drainage area, June discharge, width, depth, slope per reach; `rivers.network_match_m` and drainage area at gauges reported.
- LAYERS.md row to M1. No em-dashes.
