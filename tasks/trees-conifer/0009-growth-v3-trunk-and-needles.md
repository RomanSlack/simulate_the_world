---
id: trees-conifer-0009
layer: trees-conifer
title: growth@3, settle needle area per shoot metre, then trunk vs silhouette
status: claimed
owner: claude-agent-trees3
branch: trees-conifer/0009-growth-v3
claimed_at: 2026-12-11
depends: [trees-conifer-0002]
metric: trees/realism_heldout
---

## Goal

growth@2 (held-out realism 78.1) still has a trunk too thick for its height (height/FVS 0.62 vs 0.75 to 1.1). The two published trunk checks disagree at this crown size (FVS needs 27 cm or less, Kaufmann 1982 leaf area per diameter squared needs 35 cm or more), and the outcome hinges on an unsourced number: needle area per metre of shoot, 0.05 m2 in the checks vs 0.034 m2 implied by the render.

Lead decision (2026-12-11): keep the thick trunk until this task lands.

## Steps

1. Find measured needle density and projected or all-sided needle area per shoot length for subalpine fir (Abies lasiocarpa), or the closest measured fir; cite it. Use one value everywhere.
2. Redo the trunk sizing and the leaf-area check with that value; retry the faster-leader variant from trees-conifer-0002 if still needed.
3. Recalibrate the captured-neighbour shading constant for growth@2/3's denser crowns against a grow-stand (see world-state README open question 3).

## Acceptance

- All architecture checks in range, or a cited reason a check does not apply.
- Held-out realism not below growth@2 (78.1), confirmed on a second seed set.
- growth@1 and growth@2 hashes unchanged (new behaviour is growth@3).
