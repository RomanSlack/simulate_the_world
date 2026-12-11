---
id: trees-conifer-0010
layer: trees-conifer
title: Fix eval shoot opacity, add clean crown photos, better captured neighbours
status: claimed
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
