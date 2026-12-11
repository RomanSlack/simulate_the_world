---
id: trees-conifer-0011
layer: trees-conifer
title: growth@4, crown density on the fixed ruler plus captured-neighbour model
status: claimed
owner: claude-agent-trees5
branch: trees-conifer/0011-growth-v4
claimed_at: 2026-12-11
depends: [trees-conifer-0010]
metric: trees-conifer/realism_heldout
---

## Goal

Raise held-out realism on the fixed shoot-width ruler (trees-conifer-0010: growth@3 tune 72.53, held-out 69.38 on the original 6 held-out photos) by fixing crown density, and freeze the captured-neighbour candidate as part of a new growth@4 table and golden.

## Context

- On the fixed ruler the crown is too sparse: gap fraction by third 0.37 / 0.46 / 0.53 vs photos 0.28 / 0.35 / 0.40.
- Lead decisions (2026-12-11): the fixed ruler is the baseline; gate on the original 6 held-out photos, report the extended set as secondary; adopt the neighbour candidate (foliage from crown area, open-grown radius in back-growth, rising crown base, 1.2x radius spread) in growth@4.
- Needle area stays physically grounded (Sanchez et al. 2016 numbers); density must come from structure (shoot count, branch order, retention years, crown fill), not from inflating per-shoot area.

## Acceptance criteria

1. growth@4 held-out (original 6) beats growth@3 on the fixed ruler by at least 3 points, with 2 seeds.
2. Gap fraction by third within 0.05 of the photo medians in at least 2 of 3 thirds.
3. Needle area per shoot stays within 10% of the measured value.
4. Neighbour model mean error across the 9 grow-stand cases no worse than 12.2%.
5. growth@1, @2, @3 hashes unchanged; new golden for growth@4; replay bit-exact.

## Notes

Log every attempt in `layers/trees-conifer/experiments.jsonl`.
