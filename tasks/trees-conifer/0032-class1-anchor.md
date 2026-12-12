---
id: trees-conifer-0032
layer: trees-conifer
title: Anchor class-1 (stand on rock) cell mean to the measured albedo
status: review
owner: claude-agent-forest1
branch: trees-conifer/0032-class1-anchor
claimed_at: 2026-12-12
depends: [trees-conifer-0031]
metric: valley/rock_class_Y_p50_ratio_exposure_matched
---

## Goal

On rest class 1 cells (crowns over rock), `rock_unmix` returned f A_r + (1 - f) A_c with no rho
anchor, so the p95 rock end member (A_r, 1.71x the pure-cell median in Y) reached the screen.
With rock on, the rock class rendered 1.19-1.25x the photo at vv001 and vv014, against 0.97x
at vv001 with rock off (rock1). Pin the class-1 cell mean to rho in luminance (rule 4): the
end members then set only the rock/canopy split.

## Context

- Lead decision 2026-12-12 after rock1's vv001 cross-check: build the anchor, coordinate with
  terrain5 (geology owns `rock_unmix.slang`), score vv001 and vv009 first, vv014 second.
- The geometric factor is 1.00: `overpass_shadow.py` measured no net canopy-shadow difference
  between the HLS overpass and the vv014 view.

## Acceptance

- Rock and hand-off class p50 on vv001 and vv009 within 0.95-1.05 of the photo (class_gaps.py).
- Forest class unchanged within 0.01.
- `STW_ROCK1_ANCHOR=0` restores the old output for A/B.
