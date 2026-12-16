---
id: water-rivers-0008
layer: water-rivers
title: Drain Mountain Dell and Little Dell reservoirs and fix City Creek drainage area
status: open
owner:
branch:
claimed_at:
depends: [water-rivers-0001]
metric: rivers.gauge_area_err
---

## Goal

Two known errors in v1: the routing runs through hydro-flattened reservoirs (Mountain Dell, Little Dell on Parleys and Dell creeks) that do not exist in the Natural Present, and City Creek's drainage area at its gauge is 11.3% low. Replace reservoir surfaces with a reconstructed valley floor (with `data-pipeline`) and find the City Creek routing error.

## Acceptance criteria

- `rivers.gauge_area_err` within 5% at all 10 gauges.
- No flat water surface inside the network outside natural lakes.
