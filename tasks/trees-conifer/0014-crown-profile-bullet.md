---
id: trees-conifer-0014
layer: trees-conifer
title: growth@5, bullet-shaped crown profile (lower third near-columnar), without losing held-out realism
status: claimed
owner: claude-agent-trees7
branch: trees-conifer/0014-crown-bullet
claimed_at: 2026-12-11
depends: [trees-conifer-0013]
metric: trees-conifer/crown_shape_score
---

## Goal

trees-conifer-0013 found that growth@4 crowns are cones (width by height decile 1.00, 0.89, 0.77, 0.70) while measured subalpine fir is bullet-shaped: widest at 0.15 of crown length and nearly columnar to 0.3 to 0.4 (Ferrarese, Affleck and Seielstad 2015, table 2). The crown shape score is 34 (target 80, set by 0013). Fix the shape through growth rules (branch length and foliage retention by height), not by scaling geometry after the fact.

## Acceptance

1. crown_shape_score on the 16-tree climb set at or above 70 (80 stretch), lower-third profile error at or below 0.03 in the paper's units (real trees 0.022).
2. Held-out realism (S5c 6 photos) not below 75.57 / 77.28 beyond the measured noise (+-1 point on 4 trees; use the climb set).
3. The tune-photo widths at 0.1 to 0.4 of height (0.36 / 0.36 / 0.28) approached, not overshot.
4. Lower-to-top foliage density ratio moves toward Brown 1978 (top 2.0x), reported as a diagnostic.
5. Every attempt in experiments.jsonl, README log, gallery before/after silhouettes.
