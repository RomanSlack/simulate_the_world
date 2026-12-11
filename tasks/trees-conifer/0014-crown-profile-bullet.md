---
id: trees-conifer-0014
layer: trees-conifer
title: growth@5, bullet-shaped crown profile (lower third near-columnar), without losing held-out realism
status: done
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

## Result (claude-agent-trees7, 2026-12-11)

growth@5 (`growth::v5`, `GrowthSimV5`, golden `tests/golden/growth5.*`): first-order limb axes x1.3 at the tip, x1.8 at 4 m depth, x0.3 at 8 m (orders 2 and 3 keep growth@4's rule), plus a limiting reach (lateral caps x1.0 to 2.2 m from the stem, x0.1 at 2.7 m). 93 climb-set configs plus validation, all in `experiments.jsonl`.

| | growth@4 | growth@5 |
|---|---|---|
| shape score, seed sets 1 / 2 (climb set) | 34.0 / 34.5 (33.9) | 48.7 / 49.3 (50.1) |
| shape lower 0 to 0.4 | 35.2 / 36.2 | 62.1 / 64.0 |
| shape vs photo median | 42.6 / 43.4 | 58.4 / 59.8 |
| held out, seed sets 1 / 2 (gate) | 75.57 / 77.28 | 76.21 / 77.52 |
| held out, climb set / second set | 77.27 / 77.10 | 77.22 / 76.63 |
| tune, seed sets 1 / 2 | 86.93 / 89.62 | 87.28 / 88.32 |
| lower-third MAE, paper units | 0.054 | 0.067 |
| tune widths at 0.1 to 0.4 (photos 0.36 / 0.36 / 0.28) | 0.30 / 0.27 / 0.24 | 0.33 / 0.31 / 0.29 |
| density top third / rest (Brown 2.0) | 3.9 | 4.1 |

Acceptance: (1) not met: shape 49 to 50, not 70; lower-third MAE 0.067, not 0.03 (the paper's trees are stand-grown and half the width, so a wider lower crown moves away). A run reaching 76 to 78 exists (`c03`) but costs 3.4 to 4.1 held-out points on all four tree sets. The photos' own median scores 63 against the beta curve, so 70 to 80 conflicts with the photo evidence above z 0.5. (2) met: held out up on both gate sets. (3) met within 0.01 (the 0.3 to 0.4 bin is 0.01 over). (4) reported, moved away (3.9 to 4.1). (5) done: experiments.jsonl, README log and metrics, gallery 660 to 662, journal.

## Lead decisions (2026-12-11)

- growth@5 accepted as the default: held-out realism rose (76.21 / 77.52 vs 75.57 / 77.28) and the lower crown is near-columnar. Acceptance 1 (shape 70) not met and not required: the target was set by the lead against the Ferrarese 2015 beta curve, which describes stand-grown trees about half as wide; for open-grown fir the held-out photos are the authority.
- From now on crown shape is scored against the photos' median profile (58.4 now) as the primary shape evidence; the beta-curve score stays a secondary diagnostic.
- c03 (shape 76 to 78) rejected: it costs 3.4 to 4.1 held-out points.
- Height over FVS 0.733 vs the 0.75 bound: accepted as a known side cost; revisit with the neighbour refit.
- Follow-ups: rustfmt.toml for the workspace (do not run cargo fmt on this crate until then), refit captured-neighbour constants for growth@5.
