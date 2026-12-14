# ADR 0074 Shared surface wind and plant response

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw, grass, shrubs, trees-broadleaf, trees-conifer, weather, snow-ice

## Context

The rain walk carried drops at (-2, 1) m/s while the grass followed its fallback
(0.6, -0.8). Feeding the instantaneous gust back through the existing snow
uniform would also change snow retention and double the airborne gust.

## Decision

Resolve the surface mean once in east/north m/s. Precedence is STW_WIND,
event, standalone precipitation, explicit plant evaluation, background breeze.
The mean drives interception and transport. Storm snapshots integrate both
signed east/north displacement and scalar travel in f64. Preserve final wind
after the last precipitation knot. Subtract the first simulated frame's
integral before sending distance to single-precision particle shaders.
Constant winds use elapsed simulation seconds from that frame. Only the
periodic gust terms wrap every 4096 s. Project grass displacement in a fixed
storm or initial local frame so anchor changes cannot redirect past travel.

Use the two harmonics of the existing airborne shader as forcing. Evaluate
a first-order plant response analytically at three provisional time constants
(0.12 s grass, 0.38 s shrubs, 1.15 s trees). Send the responses separately
through frame inputs, reusing spare GPU uniform components and adding one
16-byte ECEF bend vector to the conifer stand frame. Keep the static
growth direction and the source identities fixed. Apply the same rooted
deformation to camera and shadow geometry.

## Alternatives considered

| Option | Reason to defer |
|---|---|
| Integrate a spring per plant | Extra state and initialization at every LOD transition |
| Gust the mean | Couples snow cover to motion and applies gusts twice to particles |

## Consequences

This is a local pressure model. Terrain shelter, vortices, upper-air winds and
measured species response remain separate work. Explicit stands and measured
canopy tiles move at mean tree flexibility. Unresolved cover retains its
mean shape. No new GPU pass or per-instance storage.

## How we would know we were wrong

Reject a direction reversal under a steady wind, moving root, detached shadow,
snow pulsing with gusts, discontinuous clock wrap or frame budget regression.
Compare fixed-camera calm and opposed wind stills at matched simulation times.
