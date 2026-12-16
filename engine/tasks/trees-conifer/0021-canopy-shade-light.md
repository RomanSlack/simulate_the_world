---
id: trees-conifer-0021
layer: trees-conifer
title: Canopy shade colour at vv014 (in-canopy scattering and transmission)
status: done
owner: claude-agent-forest1
branch: trees-conifer/0021-canopy-shade-light
claimed_at: 2026-12-11
depends: [trees-conifer-0019]
metric: vv014 canopy shade b* (photo +3.5), lit canopy unchanged
---

## Goal

Shaded canopy at vv014 reads sky-blue (b* about -7) where the photo's reads green (b* +3.5). Add an in-canopy multiple-scattering and transmission term if the stand lacks one, keeping the mean (rule 4).

## Outcome: no change, diagnosed

Debug 12 (`STW_STAND_DEBUG=12`) zeroes the stand radiance, so only the aerial path remains. In the lower band's shade pixels the path supplies 79% of the blue. The stand's own shaded surface is already yellow-green (b/r 0.55). Simulated through DoRF:
- brighter or greener canopy shade reaches b* +4 only at L* 33 to 35, against the photo's 18.5;
- halving the path matches L*, a* and b* together (18.2, -7.5, 3.2).

The photo's darkest 1% is L* 4.8 and neutral; the engine's floor is the path itself (L* 10 to 12, b* -16). No canopy term was added. The remaining gap (path radiance vs camera black point) is routed to camera-optics-0012. Details: `layers/trees-conifer/experiments.jsonl`, journal 2026-12-12, gallery 2026-12-12/1001.
