---
id: trees-conifer-0008
layer: trees-conifer
title: Gap fraction and far-field bake inputs for ecology (canopy_gap_fraction, ecology-0008)
status: open
owner:
branch:
claimed_at:
depends: [trees-conifer-0004, ecology-0008]
metric: trees-conifer/gap_fraction_err
---

## Goal

Publish `gap_fraction_q16` at 4 view zeniths and the crown proxy porosity per archetype, consistent with Beer-Lambert plus shoot clumping (STAR) from each tree's own leaf area, and provide canopy-patch renders for ecology's far-field bakes.

## Acceptance criteria

- `gap_fraction_err` <= 0.03 between rendered B4 geometry, the crown proxy, and the clumped Beer-Lambert prediction.
- One spruce-fir community baked by ecology from these archetypes; `ecology/handoff_luma_step` <= 0.5 at the tree stratum switch.
- No em-dashes.
