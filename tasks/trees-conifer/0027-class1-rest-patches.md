---
id: trees-conifer-0027
layer: trees-conifer
title: Class 1 non-tree rest (1 - f - tree) as discrete patches, so crowns carry only the measured tree share
status: blocked
owner: claude-agent-forest1
branch: trees-conifer/0027-class1-rest-patches
claimed_at: 2026-12-12
depends: [trees-conifer-0024, geology-0002]
metric: class 1 kfix != 1 share (crown colour clamp); class 1 mean vs no-forest (rule 4); vv014 look next to gallery 1106
---

## Goal

On v18 the crown colour factor clamps on 20.8% of class 1 pixels at vv014: the measured tree cover (0.26) carries the whole rest share 1 - f (0.40). ADR 0031 point 5: crowns carry only the tree share; the rest is drawn separately.

## Experiment (2026-12-12, forest1)

Rest drawn as planet-fixed dark patches on the rock (jittered 4 m 3D lattice, Boolean cover = rest share of the non-crown ground, albedo the cell's rest member, crown shadows applied), `STW_ROCK_PATCHES=0` off. Branch commit only, not for merge.

| vv014 class 1 | 0024 (patches off) | patches rp 1.5 m | patches rp 2.5 m |
|---|---|---|---|
| kfix != 1 share | 0.207 | 0.153 | not measured |
| mean vs no-forest (linear r, g, b) | 1.068, 1.029, 1.047 | not measured | 0.912, 0.922, 0.937 |
| median Y class 1 (photo 155.6) | 159.7 | 148.3 | |

Verdict: rejected on the lead's gate (gallery 1109): the face reads busier and more olive than 1106, and the mean overshoots dark. The clamp stays until shrubs draws the rest (ADR 0031). First build hung the GPU: a `continue` in the 27-cell loop; the loop without it works (kept for reference).

## Findings worth keeping

- 0024 on v18 is 3 to 7% brighter than the no-forest reference on class 1: where kc clamps, kfix rescales the stand's rg but the resolve shows the rock material, so the rest share shows as rock. That is the rule 4 debt the clamp leaves.
- Patches at 3 to 5 m are 3 to 5 px at 6 km: they read as noise, not shrubs. Shrubs need their own look (lit clumps), not dark dots.
