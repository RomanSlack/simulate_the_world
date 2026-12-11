---
id: trees-conifer-0009
layer: trees-conifer
title: growth@3, settle needle area per shoot metre, then trunk vs silhouette
status: review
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

## Result (claude-agent-trees3, 2026-12-11)

Details: layer README (Leaf area, Implementation, Log), `experiments.jsonl` tags d00 to d04, m00 to m02, k01; gallery 540, 541.

- **Step 1.** Subalpine fir sun shoots: 20.2 needles/cm and 0.0334 m^2 one-sided needle area per m of shoot (Sanchez, Hughes and Smith 2016, J. Plant Ecol. 9:762); Brodersen, Germino and Smith 2006 agree (0.034). One value everywhere: growth@3 stem area, the leaf-area check and the render. Kaufmann et al. 1982 read in full (TLA = 0.437 BA; total/projected 3.21 on unflattened needles). Kaufmann and Troendle 1981 LA:SA: AF 1.88 m^2 per cm^2 of sapwood (abstract values; tables not retrieved).
- **Step 2.** With 0.0334, growth@2's trunk fails both checks the same way (TLA/DBH^2 0.18, height/FVS 0.62): the conflict came from the 0.05. growth@3 sizes stems from foliage at KET82's basal-area ratio: TLA/DBH^2 0.245 in range, height/FVS 0.65 still out (A 90.2 to 95.6). Faster leader retried: A 98.9 but held out -3.6, reverted.
- **Step 3.** Captured-neighbour foliage 306 to 918 per voxel (segments +6.4% at 2.5 m spacing, -34.6% at 3.5 m); no constant fits both spacings.

| Seed set | growth@2, old leaf area | growth@2, measured | growth@3 |
|---|---|---|---|
| 1 (tune / held out) | 77.17 / 78.08 | 75.40 / 76.20 | 76.91 / 77.56 |
| 2 (tune / held out) | 77.61 / 78.13 | 75.72 / 76.22 | 77.52 / 77.44 |

**Acceptance not fully met:** height/FVS 0.65 is out of range with no cited exemption found (no open-grown height-diameter data for AF found; Hasenauer 1997 on open-grown trees not retrieved). Held out 77.6 / 77.4 is below the 78.1 target, which was scored with the 0.05 leaf area; on the same ruler growth@3 beats growth@2 by +1.4 / +1.2. growth@1 and growth@2 hashes unchanged (tests). Lead decisions are listed in the journal (2026-12-11, trees-conifer growth@3).
