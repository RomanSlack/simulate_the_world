# ADR 0132: Air in shadow does not glow

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** atmosphere, apps/stw (registration), clouds and terrain (read only)

## Context

Every aerial perspective in the engine assumes the air in front of the scene is sunlit all the way. At low sun that is wrong for most of the view: haze in front of a shaded ridge glows as if the ridge were not there, and gaps in the clouds throw no beams. `atmosphere.composite` hid the worst case near the sun with four depth samples in screen space, which changed as blockers left the frame.

## Decision

Two passes run after the clouds are composited.

1. `atmosphere.shafts` marches 28 steps per half-resolution pixel through the same single-scattering integrand as the haze, and integrates only the part whose air is in shadow. Cloud shadow is the published sun-transmittance map (ADR 0037), faded through each layer's height. Terrain shadow is a 512 by 512 map over 102 km holding the altitude under which terrain hides the light, rebuilt when the light moves 0.02 degrees.
2. `atmosphere.shafts_composite` subtracts that light from `color.hdr`.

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
