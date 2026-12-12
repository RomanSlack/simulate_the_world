---
id: trees-conifer-0028
layer: trees-conifer
title: Class 1 crown shape measured from the lidar CHM (replaces the community form on measured cells)
status: review
owner: claude-agent-forest1
branch: trees-conifer/0028-class1-crown-height
claimed_at: 2026-12-12
depends: [trees-conifer-0024, geology-0002, data-pipeline-0012]
metric: class 1 shaded share of lit ground per cover bin vs the lidar ray-cast; class 1 mean vs no-forest (rule 4); vv014 A/B against gallery 1106
---

## Goal

The shadow check (2703611) found the stand over-shades class 1 above cover 0.25 (0.575 vs 0.479, 0.755 vs 0.651). The lead asked for the crown size to come from measured data, not the community form guess.

## What changed in scope

The first plan was a per-cell canopy-height field (ADR 0025 decision 9: C.cover bytes 2 and 3, geology.canopy). That was dropped before any field was built: the stand's shade model sees the form only through r / b and hc / b, so sizing crowns from a measured top (all three in proportion) gives the same shade at any height. Decision 9 stays Proposed, to be re-argued only if a crown-size test against the CHM shows the per-cell top matters visibly. The lead then asked for the shape to be measured from the 1 m CHM (crown segmentation), not fitted to the shade bins, and checked on held-out tiles.

## Acceptance

- Shade share per cover bin moves toward the lidar ray-cast on tiles not used for the shape (validation, no tuning).
- Rule 4: class 1 mean vs no forest at fixed exposure within 1%.
- A/B at vv014 against gallery 1106.

## Result

See `layers/trees-conifer/experiments.jsonl` (0028 lines) and the README log. Gallery 1110.
