# ADR 0193: Small plants change form gradually, organ by organ, at their own place

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** flowers; a pattern for every layer that draws small instanced plants

## Context

`flowers.cull` decided each frame, from a plant's hash and its distance, whether the plant is drawn (34 to 58 m) and with which of four
meshes (sizes 280, 95 and 36 px for half a metre, that is about 2.6, 7.8 and 21 m at 40 degrees and 1080 lines). The hash spreads the
changes over the ground, so no line moves across the picture, but each single plant still appeared, or swapped its whole mesh, in one frame.
Temporal filtering then either smears the change or lets it through.

What the measurement said (bench/motion/layers.sh and rest.py: change left after moving the last frame with depth and both cameras):
Two slow flights of 60 frames, 1920x1080, calm air, pod 4 (RTX PRO 4500), mean luma levels per ground pixel. Two runs of one build agree to 0.001.

| Run | owner, walk 1.4 m/s | olympus-air, 40 m/s |
|---|---|---|
| whole picture | 0.112 (over 12 levels: 0.019 % of pixels) | 0.059 (0.006 %) |
| broad one-frame steps | 0 | 0 |
| largest part | grass: 85 % of the rest on 75 % of the ground | spread evenly; conifers 0.127 on 0.9 % |
| without trees / forest / shrubs | 0.111 / not run / 0.112 | 0.052 / 0.051 / 0.054 |
| without flowers / steppe / near shadows | 0.112 / 0.112 / 0.112 | not run / not run / 0.059 |
| without grass | **0.639** (steppe ground cover, hidden under the grass in the real picture) | 0.059 |

Both poses are calm, and flowers do not show in either. This layer was therefore NOT chosen as the worst of that ranking (that is grass, which has
an owner) but because each of its changes takes one frame by construction and `motion` already has the trees and shrubs (ADR 0148).

## Decision

Stable by construction instead of filtered afterwards. All in the instance list, nothing on the CPU, nothing tied to the screen:

1. **Fade in per plant.** Opacity `saturate((1.25 w - u) / 0.25)`, `w` the drawn share at this distance, `u` the plant's hash. A quarter of the
   hand-over (some metres of walking) per plant instead of one frame. The tint beyond takes one minus the exact mean of that ramp
   (`plants_mean`), so plants and tint together cover the ground once at every distance (test `plants_and_tint_cover_the_ground_once`).
2. **Mesh change per organ.** Over 0.32 octaves of size, centred on the old threshold, the plant is in both lists. Each organ (petal, leaf, disc)
   carries a random byte already: organs of the coarse mesh fade out in that order while those of the fine mesh fade in with the complementary
   weight, so the expected covered area and colour stay. Stems stay in both meshes, so no flower floats.
3. **List entry:** plant 18 bits, share 6, which mesh 1, opacity 7. A compile-time assertion keeps `MAX_PLANTS` inside 18 bits.

Behind `STW_FLOWERS_GRADUAL=1`, off by default: **no picture of it exists yet.**

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Screen-space dither, as ADR 0148 (trees, shrubs) | right for a traced far form; for a few pixels of petal the pattern itself is the noise |
| Near form in front, then the far form leaves (ADR 0148) | the two meshes have different silhouettes, so the plant swells half way |
| Grow the plant from the ground | changes size and height, not only presence |
| Leave it to the temporal filter | the clip passes a bright petal at once, by design |

## Consequences

- Plants inside a band are drawn twice (roughly a quarter of the plants between 2.4 and 23 m). Not timed.
- Faded organs blend, and still write depth: a plant behind a nearly clear petal is hidden by it for a moment.
- Not solved: petals and stems thinner than a pixel are still drawn as hard geometry. Their width needs an axis per vertex.
- `swarm/fast-flowers` reads the list entry as a plant index in `lean_in[list[inst]]`: merged together it must be `lean_in[entry & 0x3ffff]`.

## How we would know we were wrong

State on 2026-12-25, 01:25: the shader compiles, the crate's 8 tests passed (STW_SKIP_GPU=1) with the change on by default; the later switch line
(`STW_FLOWERS_GRADUAL`) is not compiled. The app was never linked with it, so there is no before and after, no cost and no blind verdict.
Reviewer 3 (reading 47cd3b3b) found three things to settle first:

1. Faded organs blend but write full depth, unsorted, so they cut out plants drawn after them, and the two meshes of one plant do it to each other.
   Next step: replace the blending by a discard against a hash fixed to the organ (its uv and random byte), which keeps rule "nothing tied to the screen".
2. Plants in a band sit in two lists; a full list drops one half and leaves the plant half faded. Print the largest list in the densest meadow.
3. Triangles and p50 of the flower passes, on against off.

The test: `bench/motion/layers.sh OUT meadow:full meadow:gradual meadow:flowers`, then rest.py and pairs.py. `gradual` must lower the rest on the flowers'
own pixels and win the blind strip; otherwise drop it.
If plants look half transparent in a still, or the flower pass costs more than 1.2 times, the bands are too wide.
