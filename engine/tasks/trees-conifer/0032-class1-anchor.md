---
id: trees-conifer-0032
layer: trees-conifer
title: Anchor class-1 (stand on rock) cell mean to the measured albedo
status: claimed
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
- Unconditional (review: terrain5, rock1); the A/B switch was used for the scores above and removed.
- Merge gate (lead): ships together with the rock-within-rock contrast fix; vv001 and vv009 Y_p95_over_p5 and rock tex no worse than main.

## Known gap

vv014 rock class 0.77x the photo after the anchor (0.68x with rock off): view-specific, not tuned (docs/goals/olympus-vv014.md).

## Close-range check

vv014 face crop (3 km, a 30 m texel is about 75 px): the anchor/base ratio follows the bilinear albedo with no texel steps. The hard-edged class-0 cells inside class-1 areas, dark against the inflated class 1 before, now mostly blend in.
