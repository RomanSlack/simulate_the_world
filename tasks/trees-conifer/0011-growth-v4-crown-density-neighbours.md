---
id: trees-conifer-0011
layer: trees-conifer
title: growth@4, crown density on the fixed ruler plus captured-neighbour model
status: review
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

## Result (claude-agent-trees5, 2026-12-11)

Details: layer README (Captured neighbours, Metrics, Implementation, Log), `experiments.jsonl` (trees-conifer-0011 lines: `p*`, `q*` on seed sets, `c*` on a 16-tree climb set, `n*` neighbours); gallery 640 to 642.

growth@4 = growth@2's engine with four new switches (off in growth@1 to @3) and a new table. Kept, by effect (climb-set ablation, tune points lost when removed): light step 64 -> 96 mm, the light model at the measured needle area (-6.9); lateral caps x1.5 at the leader tip falling to x0.6 at 7 m depth (-6.9; judgment, AF magnitudes UNVERIFIED); shoot direction noise 2.5x on lateral orders (-5.3; judgment); the new-shoot minimum radius thickens only the twig, so stems are sized from foliage alone (-5.2); leader x1.1 (-1.5); whorls of 3 to 6 buds (-1.2); up to 6 internodal branches (-1.2). Needle area per metre of shoot unchanged.

| Criterion | Result | Pass |
|---|---|---|
| 1. Held out (S5c's 6) beats growth@3 by >= 3, 2 seeds | seed set 1: 69.38 -> 75.57 (+6.19); seed set 2: 68.89 -> 77.28 (+8.39). Tune 72.53 -> 86.93, 71.65 -> 89.62 | yes |
| 2. Gap by third within 0.05 of photo medians in >= 2 of 3 | seed set 1 0.298 / 0.331 / 0.421, seed set 2 0.302 / 0.328 / 0.407 vs tune medians 0.278 / 0.350 / 0.397: 3 of 3 on both. Vs held-out medians 0.221 / 0.350 / 0.424: 2 of 3 (lower third 0.08 too open) | yes |
| 3. Needle area per shoot within 10% of measured | 0.0334 m^2/m, unchanged; density came from 35% more foliated shoot length (3,412 -> 4,620 m per tree) and its placement | yes |
| 4. Neighbour mean error over 9 grow-stands <= 12.2% | 11.2% (2.5 m +13.3, 3.0 m +15.0, 3.5 m -8.2), constants refitted on growth@4 trees | yes |
| 5. growth@1..@3 hashes unchanged; growth@4 golden; replay bit-exact | all frozen goldens and spike hashes pass; `growth4.*` identical on 1, 2, 7, 16 threads and in a second process | yes |

Also: every architecture check in range for the first time on seed set 1 (A 100; height/FVS 0.755); seed set 2 99.9 (0.748). Extended held-out set: 63.1 -> 70.2 and 62.7 -> 72.2.

Open: held out still lags tune by 11 to 12 points (held-out photos have a lower centroid and boundary dimension than tune; held-out I group fell 51.8 -> 49.4); the held-out lower third is denser (0.22) than growth@4 (0.30); one-thread replay of an 80-year growth@4 tree 0.95 s at load 22 (growth@3 0.65 s), right at the 1 s line.
