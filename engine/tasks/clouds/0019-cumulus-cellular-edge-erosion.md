---
id: clouds-0019
layer: clouds
title: Cellular (Worley) lobes on cumulus edges so silhouettes from above erode like photos
status: open
owner:
branch:
claimed_at:
depends: [clouds-0018]
metric: edge_D_big (layers/clouds/tools/above/score.py; main 1.095 after 0018, CC photos 1.192)
---

## Goal

From above, big-cloud outlines are too smooth: `edge_D_big` 1.095 against 1.192 in 7 CC photos. clouds-0018 showed that the gradient-noise billows cannot fix this. Fine-octave gain, deeper bays at the outline and vertical stretching were each neutral or worse. Seen from above, the silhouette is the union of the horizontal sections, and uncorrelated 3D bumps fill each other's bays. Real cumulus show rounded lobes with deep cusps between them. Vitrine erodes its edges with Worley noise at 980 and 340 m.

## Plan

- Add a periodic Worley (F1, inverted) channel, CPU-generated like the gradient channels (an `R8` 128^3 volume is 2 MB).
- Use it on the cumulus edge only, at 2 to 3 octaves (about 600, 250 and 100 m). It should carve cusps (density times a smoothstep of the Worley value near the outline) rather than displace.
- Keep the mean surface (rule 4) and the coverage calibration.
- Expect 2 to 3 extra fetches per cumulus sample near edges; measure them. The clouds pass is already over budget (clouds-0011), so state the cost and get the lead's approval.

## Acceptance

- `edge_D_big` at least 1.15 on the from-above view set, with no rise in `frags_near`.
- Owner-view crop not worse.
- Cost stated (L40S, and the 4070 SUPER when available); parity and determinism tests pass.
