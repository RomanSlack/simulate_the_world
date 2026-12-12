---
id: trees-conifer-0019
layer: trees-conifer
title: The stand reads geology.rock (ADR 0025) instead of its slope cutoff
status: claimed
owner: claude-agent-forest1
branch: trees-conifer/0019-rock-stand
claimed_at: 2026-12-11
depends: [geology-0001, trees-conifer-0018]
metric: valley-view/vv014 forest fraction vs the photo (42%), forest-pixel mean vs no-forest
---

## Goal

Stands stop where the quartzite is. The stand reads `geology.rock` (ADR 0025), unmixes its per-pixel cover from the albedo without the rock fraction (`rock_unmix`, shared with the resolve), and drops its 42 to 55 degree slope cutoff where the field has data. The resolve composites rock and the rest separately, so a footprint with rock cover e shows e of rock however dense the stand is.

## Acceptance

- At the solved vv014 pose with `--rock` on v4 pages: forest fraction within 25% of the photo's 42%; forest pixels within 5% of the no-forest mean (rule 4).
- Without `--rock` nothing changes (a 1 x 1 stand-in with w 0).
- Owner view unchanged within noise.
- Gallery engine | photo | crops, experiments.jsonl, README log, journal.
