---
id: trees-conifer-0010
layer: trees-conifer
title: Fix eval shoot opacity, add clean crown photos, better captured neighbours
status: review
owner: claude-agent-trees4
branch: trees-conifer/0010-eval-photos-neighbours
claimed_at: 2026-12-11
depends: [trees-conifer-0009]
metric: trees/realism_heldout
---

## Goal (from trees-conifer-0009 review, lead decisions 2026-12-11)

1. The realism render draws each shoot silhouette about 2x wider than measured sun shoots (3.0 cm per m vs about 1.5). Fix the evaluation first and re-score growth@2 and growth@3 on the fixed ruler before any new climb.
2. Tune and held-out photos disagree on lower-crown density (gap 0.28 vs 0.22); only 2 held-out photos show a whole clean crown. Add openly licensed clean whole-crown photos of subalpine fir (evaluation only, under /data/stw, never in git or gallery), keeping a held-out split.
3. Captured neighbours: a uniform foliage cone cannot fit both 2.5 m and 3.5 m spacing (+6.4% vs -34.6% segments). Propose a better neighbour shape and define `crown_r_mm` for captured neighbours with world-state (contract note in both READMEs).

## Acceptance

- Re-scored table for growth@2 and growth@3 on the fixed ruler.
- At least 4 new clean held-out crowns, licences recorded.
- Neighbour model within 10% segments of grow-stand at both spacings, or a measured reason why not.

## Result (claude-agent-trees4, 2026-12-11)

1. **Ruler fixed.** Shoots drawn 1.87 cm wide: measured mean silhouette 0.439 x 0.0334 = 1.47 cm per metre (Sanchez et al. 2016, same shoots as the needle area) drawn as a capsule, x 4/pi. Re-scored, same trees (hashes equal d01, m01, d00, m00):

   | Version | Seed set | S5c ruler (tune / held out) | Fixed ruler | Fixed ruler, extended held-out set |
   |---|---|---|---|---|
   | growth@3 | 1 | 76.91 / 77.56 | 72.53 / 69.38 | 72.53 / 63.07 |
   | growth@3 | 2 | 77.52 / 77.44 | 71.65 / 68.89 | 71.65 / 62.67 |
   | growth@2 | 1 | 75.40 / 76.20 | 70.16 / 67.77 | 70.16 / 61.23 |
   | growth@2 | 2 | 75.72 / 76.22 | 69.20 / 67.19 | 69.20 / 60.79 |

   Gaps by third (growth@3, seed set 1) 0.31 / 0.40 / 0.47 to 0.37 / 0.46 / 0.53. The eval rasterizer does not have S12's f32 ray-cylinder bug (2D orthographic capsules in f64 on tree-local coordinates).
2. **Photos: 1 of 4.** abla-22 (public domain, NPS) is a whole clean held-out crown; abla-23 (CC0) is recorded but excluded (Otsu fails on its forest band). Screening covered Commons, Openverse and all 5,015 open-licensed iNaturalist AF photos; near misses and rejections are on record in `$STW_DATA/bench/refs/candidates-tc0010/candidates.json`. Measured reason for the shortfall: the open collections hold almost no whole open-grown AF crowns against sky. Held-out lower-third gap median 0.22 to 0.26 (tune 0.28).
3. **Neighbours.** `crown_r_mm` = crown-outline radius, contract text in both READMEs (no world-state code change). Candidate k09 vs growth@3's cone, centre-tree segments vs grow-stand, mean of 4 stands: 2.5 m +16.9% (cone +11.7%), 3.5 m -10.3% (cone -36.1%), 3.0 m +1.1% (cone -19.8%). Not within 10% at both spacings. Measured reasons: one centre tree is chaotic at about 8 points (k10), and the closed stand's missing shade is crown interlock, not foliage mass (k08). Mechanism off in growth@1 to @3; adopting it is a growth@4 decision.
