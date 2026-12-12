---
id: trees-conifer-0024
layer: trees-conifer
title: Stand on rock (ADR 0025 rest class 1): conifer crowns over rock ground on the cliff band
status: review
owner: claude-agent-forest1
branch: trees-conifer/0024-stand-on-rock
claimed_at: 2026-12-12
depends: [trees-conifer-0019, geology-0001]
metric: vv014 cliff band (crop3 local contrast, dark fraction, shade) and rule 4 (forest / no-forest)
---

## Goal

Contract agreed with rock1 (lead, 2026-12-12). On rest class 1 cells, `rock_unmix` returns `stand_on_rock` and `gap = a_rock`. The stand draws conifer crowns over rock ground whose mean is the canopy member `a_rest = A_c`, so the band shows no olive ground. The resolve composite is unchanged.

## Done

- `rock_stand_cover` (shader and CPU twin, test): the cover at which crowns plus rock gaps match A_c's luminance at the reference geometry.
- The ground is the rock. A per-channel crown factor (0.5 to 2) carries the rest of A_c, and the reference and view factors keep the mean.
- On rock, membership is uniform and explicit crowns stay on at closed cover.

## Result (vv014, L40S, v4, `--rock`)

Rule 4 holds: whole frame 0.986/0.983/0.996, lower band 0.955/0.946/0.975 of no-forest. The vv014 scores are mixed: crop3 17.6 (before 22.2, photo 25.9), dark 0.240 (0.233, 0.226), shade 24.0% (23.3, 22.6). Gallery 2026-12-12/1003. Next levers: the rest share (geology), and crown size and darkness on rock (smaller spruce-fir crowns, deeper crown self-shadow at 6 km).

## Open before done (lead, 2026-12-12)

Local contrast fell (crop3 22.2 to 17.6; photo 25.9), which is the wrong direction. Find out why before closing. Hypothesis: at 6 km a 4 to 8 m conifer is under a pixel, so crowns spread evenly blur to grey. The photo shows clustered dark groups along ledges. Next try: clump crowns onto the ledge sub-cells of geology's q mask (the low-q, non-rock sub-cells), rather than uniform membership. Status stays review until then; this merges with the rock stack.

rock1's photo check (2026-12-12), vv014 cliff band (rows 250 to 700, share of terrain), rock / green / shade / other:

| Source | rock | green | shade | other |
|---|---|---|---|---|
| Photo | 59.4 | 11.4 | 10.1 | 19.2 |
| Engine, no rock | 29.0 | 18.1 | 10.5 | 42.5 |
| Engine, --rock (field v11) | 49.2 | 20.5 | 9.9 | 20.5 |

- About 41% of the band is non-rock on screen, so the face is not "mostly rock with sparse trees".
- f may be about 0.1 low on the face. rock1 is re-checking it.
- Green is twice the photo's. So the crowns on rock should come out darker and less saturated ("other", not "green"), not sparser. Combine this with the ledge-clumping idea.
