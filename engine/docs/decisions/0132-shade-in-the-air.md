# ADR 0132: Air in shadow does not glow

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** atmosphere, apps/stw (registration), clouds and terrain (read only)

**Not ready to accept (2026-12-25).** Blind reviews preferred the picture without this pass three times: goldenhour-981837073 and -981855685 against the swarm branch, -981848573 against `STW_SHAFTS=0` with the new camera. Better: clouds beside the sun, beams, warmth. Worse: shaded land into the sun becomes one dark mass without haze layers, and clouds beside the sun get dark blue cores. Adding the light clouds scatter forward and pass on (goldenhour-07) reduced the blue but did not change the verdict.

## Context

Every aerial perspective in the engine assumes the air in front of the scene is sunlit all the way. At low sun that is wrong for most of the view: haze in front of a shaded ridge glows as if the ridge were not there, and gaps in the clouds throw no beams. `atmosphere.composite` hid the worst case near the sun with four depth samples in screen space, which changed as blockers left the frame.

## Decision

Two passes run after the clouds are composited.

1. `atmosphere.shafts` marches 28 steps per half-resolution pixel through the same single-scattering integrand as the haze, and integrates only the part whose air is in shadow. Cloud shadow is the published sun-transmittance map (ADR 0037), faded through each layer's height. Terrain shadow is a 512 by 512 map over 102 km holding the altitude under which terrain hides the light, rebuilt when the light moves 0.02 degrees.
   The march yields the shaded share of the in-scatter, in front of the cloud on the ray and behind it. Each share is multiplied by the haze `atmosphere` and `clouds.reconstruct` put there, so shade can at most remove the direct light that the picture holds. A plain difference of two integrals went below zero beside the sun.
2. `atmosphere.shafts_composite` subtracts that light from `color.hdr`. The loss is stored without the aerosol phase, which is applied per pixel: within 1 degree of the sun it changes too much over an 8 pixel block to average.

`atmosphere.composite` also gives sky pixels up to 2 degrees below the model sphere's horizon the sky at that horizon. Land lower than the ground under the camera exposes such pixels, and they showed the sphere's nearly black ground as a bar under the setting sun (cause found by lane water-snow).

Nothing is ever added, so a beam cannot be brighter than clear air. The screen-space estimate in `atmosphere.composite` is removed. `STW_SHAFTS` scales the effect for A/B (0 turns it off).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Radial blur from the sun's screen position | Ignores distance, fails when the sun is outside the frame |
| Shadowed froxels | 32 slices over 128 km are kilometres thick where the beams are |
| Add beams on top of the haze | Brightens air that is already counted as fully lit |

## Consequences

Multiple scattering stays unshadowed, so wide shade is slightly too bright. Trees and grass do not shade the air: a forest edge needs a near volume. Reflections in water still see unshadowed air.

## How we would know we were wrong

Negative or black pixels next to the sun, a beam that does not end at its cloud gap, a visible edge at 48 km, or a cost above 0.5 ms on the reference machine. Cost is not yet timed: a still on a shared RTX 4090 logged a median of 0.19 ms and a p99 of 2.97 ms, with other renders on the same GPU.
