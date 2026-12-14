# ADR 0074 Shared surface wind and plant response

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw, grass, shrubs, trees-broadleaf, weather, snow-ice

## Context

The rain walk carried drops at (-2, 1) m/s while the grass followed its fallback
(0.6, -0.8). Feeding the instantaneous gust back through the existing snow
uniform would also change snow retention and double the airborne gust.

## Decision

Resolve the surface mean once in east/north m/s. Precedence is STW_WIND,
event, standalone precipitation, explicit plant evaluation, background breeze.
The mean drives interception and transport. Events keep their integrated travel.
Constant winds use elapsed simulation seconds from startup for launch distance.
Only the periodic terms wrap every 4096 s.

Use the two harmonics of the existing airborne shader as forcing. Evaluate
a first-order plant response analytically at three provisional time constants
(0.12 s grass, 0.38 s shrubs, 1.15 s trees). Send the responses separately
through frame inputs, reusing spare GPU uniform components. Keep the static
growth direction and the source identities fixed. Apply the same rooted
deformation to camera and shadow geometry.

## Alternatives considered

| Option | Reason to defer |
|---|---|
| Integrate a spring per plant | Extra state and initialization at every LOD transition |
| Gust the mean | Couples snow cover to motion and applies gusts twice to particles |

## Consequences

This is a local pressure model. Terrain shelter, vortices, upper-air winds and
measured species response remain separate work. Coarse cover and canopy
patches retain their mean shape. No new GPU pass or per-instance storage.

## How we would know we were wrong

Reject a direction reversal under a steady wind, moving root, detached shadow,
snow pulsing with gusts, discontinuous clock wrap or frame budget regression.
Compare fixed-camera calm and opposed wind stills at matched simulation times.
