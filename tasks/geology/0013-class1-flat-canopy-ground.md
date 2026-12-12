---
id: geology-0013
layer: geology
title: Flat dark-green patches with straight edges beside near rock (rest class 1 canopy member drawn as ground)
status: open
owner:
branch:
claimed_at:
depends: [geology-0004]
metric: visual at B3/B4 (gallery 1400, 1402); rule 9 flat share; owner view and vv014 unchanged
---

## Goal

Remove the flat, straight-edged dark-green patches next to rock exposures in close views (gallery 1400, Big Cottonwood canyon mouth from 60 m). They are a rule 9 violation: a flat colour with no detail.

## Diagnosis (terrain5, 2026-12-12, L40S, gallery 1402)

**Mechanism:**
1. The cell has rest class 1 (stand on rock, ADR 0025 amendment). There, `rock_unmix` replaces the rest's albedo with the conifer canopy end member `ends[0]`, a flat average of crowns, shadows and gaps.
2. The app resolve (`apps/stw/shaders/app.slang`, `c *= mix.a_rest / rho`) applies it to every non-rock pixel of the cell.
3. That is only right where the stand then draws its class 1 crowns over the pixel (`on_rock1`). At B3/B4 the stand does not draw there (the near trees and grass take over), so the ground itself becomes the flat canopy colour.
4. The straight edges are the 38 m cell borders.

**Probe** (temporary, reverted): magenta where `stand_on_rock && !on_rock1 && e < 0.5`.
- It matches the green patches exactly at the gallery 1400 pose (0.63% of the frame).
- Owner view and vv014: 0 pixels.

So this is a close-range defect only.

## Plan

Where `stand_on_rock` and the stand did not draw (`!on_rock1`), use the ordinary residual rest, `(rho - f seen) / (1 - f)` clamped as for class 0, instead of `ends[0]`. Mechanism:
- `RockMix` carries both values;
- the resolve picks by `on_rock1`.

The cell mean is kept (rule 4), and the ground keeps terrain's detail.

Touches geology's `rock_unmix.slang` and the app resolve: coordinate with trees-conifer (the stand uses the same struct).

## Acceptance

- No flat-colour patches at the gallery 1400 pose: the probe count is 0 and the patch area carries terrain detail.
- Owner view and vv014 within run noise.
- Rule 4 cell mean within 2%.
