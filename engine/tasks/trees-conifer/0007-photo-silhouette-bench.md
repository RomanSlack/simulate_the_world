---
id: trees-conifer-0007
layer: trees-conifer
title: Move the S5b realism score into the bench with a held-out reference protocol
status: open
owner:
branch:
claimed_at:
depends: [trees-conifer-0002]
metric: trees-conifer/silhouette_score; trees-conifer/arch_score
---

## Goal

Turn the S5b scorer (architecture vs literature; silhouette, gap and image statistics vs licensed reference photos) into a bench scene `trees-conifer-specimen` whose held-out references agents see only as pass or fail (bench rules), and grow the reference set to at least 40 photos per species with location and date.

## Acceptance criteria

- Licence manifest committed; photos only under `$STW_DATA` (gitignored), never in the gallery or git.
- Score reproducible to 0.1 points across runs; held-out split by photographer or site, not by image.
- Report sensitivity: S5 baseline vs S5b final must differ by more than the spread across tree seeds.
- Shaded colour renders compared with photos (luminance histogram, colour of the crown), not only binary silhouettes.
- No em-dashes.
