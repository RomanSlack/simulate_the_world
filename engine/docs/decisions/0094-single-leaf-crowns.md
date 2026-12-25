# ADR 0094: Broadleaf crowns as wood and single leaves, in riparian groves

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** trees-broadleaf, ecology (riparian cover)

## Context

The owner calls the valley trees "previz plastic bright green". Crowns were 0.45 to 0.75 m
alpha-tested cards strung on a few limbs. At distance each card became an opaque disc up to
2.4 m wide. Trees were scattered evenly over the mapped riparian strip.

## Decision

1. **Wood by space colonisation** (Runions, Lane and Prusinkiewicz 2007) toward points in the
   outer shell of 8 to 16 foliage lobes, from explicit scaffold limbs. Radii follow the pipe
   model, solved for the species' trunk diameter.
2. **One 16 byte record per leaf** (22,000 to 350,000 a tree), drawn as two folded opaque
   triangles by vertex pulling. The list is in random order. The vertex shader draws the
   first k leaves, k proportional to the squared pixel height of the tree, and scales them by
   sqrt(N / k). This is stochastic simplification (Cook et al. 2007): leaf area holds at any
   distance, and the last fifth of the drawn leaves grow in, so there are no level switches.
3. **Light.** Each record holds the leaf optical depth to the crown surface along six axes.
   The sun map supplies blockers beyond half a metre within its range. Upper and lower sides
   have separate reflectance, plus transmission, a waxy GGX lobe and reflected sky. DeLucia
   et al. (1996) report 10% (upper) and 30% (lower) reflectance at 550 nm for *Populus
   deltoides*. The other values are fits to photographs in the same range, not measurements.
4. **Groves.** Riparian trees stand in discs of 30 to 75 m radius (level 16 lattice), cover
   0.62 inside and 0.035 between, with saplings and coyote willow under them. This raises mean
   cover above the LANDFIRE class midpoint of 0.135. It is a judged landscape.

Conifers and measured canopy patches keep the card path.

## Alternatives considered

| Option | Why not |
|---|---|
| Better cards (the 0004 crown lighting branch) | Silhouette and parallax stay flat; its sky reflection term is reused |
| Leaf mesh per level of detail | More memory, visible switches |

## Consequences

- About 70 MB for 30 crowns, grown in about 0.3 s on the pod.
- Beyond 3 km the stand and the ground colour still use the ecology cover, so groves thin out there.

## How we will know it worked

Blind photo reviews in `experiments.jsonl`, and the pass times in the layer README.
