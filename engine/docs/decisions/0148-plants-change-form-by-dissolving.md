# ADR 0148: Plants change form by dissolving

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** render-core (shared helper), trees-conifer, trees-broadleaf (instance lists), shrubs, apps/stw

## Context

A conifer is a traced spire far away and drawn shoots near by (420 to 300 m); a shrub is a traced crown far away and drawn
leaves near by (160 to 110 m, sagebrush 90 to 60 m). Which plants exist, and where, no longer changes with the camera: both
come from planet-fixed cells. But each plant changed its form in one frame, at the distance its hash picks. In the `brush`
clip of `bench/motion` (oak, 80 frames) that is 67 one-frame depth events, now 0. Flying in on a conifer slope (300 to 420 m): 33, now 0.

## Decision

1. A plant's hash and distance give a progress from 0 (far form only) to 1 (near form only), spread over a quarter of its
   range instead of a single distance. `layers/render-core/shaders/dissolve.slang`, CPU twin `src/dissolve.rs`.
2. First half: the near form grows in, leaf by leaf or shoot by shoot (each element has its own hash), in front of the
   complete far form. Second half: the far form leaves pixel by pixel. So the plant is never see-through on the way.
3. The pixel pattern is interleaved gradient noise that moves every frame under TAA and stands still without it.
4. Ground that a new conifer map covers and the last one did not changes to the mapped trees pixel by pixel over 60 frames.
5. Which plants exist stays decided by integer hashes and data. Only the drawing of a form uses these continuous shares.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Blend both forms by alpha | needs sorted transparency; the visibility buffer has none |
| Dissolve both forms against each other pixel by pixel | half the pixels show the ground behind the plant when the two outlines differ |
| Switch below one pixel | a 10 m conifer is a pixel tall only beyond 10 km |

## Consequences

Within the band both forms are drawn, so a plant costs the sum of the two for a quarter of its range. Any new far form (the
skyline trees above ridges) has to use the same progress, or it leaves a gap or a double.

## How we would know we were wrong

The depth and brightness steps of the `brush` clip and of a conifer hand-over clip do not fall, the pattern shows as grain in stills, or the
near plant passes cost more than their slice of the budget.
