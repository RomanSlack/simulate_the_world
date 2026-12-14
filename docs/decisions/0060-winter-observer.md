# ADR 0060. Near surface observer and winter illumination

**Status** Proposed
**Date** 2026-12-13
**Affects** apps/stw, camera-optics, snow-ice, grass, weather

## Context

A stationary low view of the winter front resolved no snow slopes below
the 25 cm octave. Grass cylinders used the same integrated lighting across
the entire width. The camera convolved the scene at one focus setting.
The valley obscured these differences. A 30 cm view makes them clear.

## Proposal

Expose the existing reversed-Z depth to an opt-in camera observer. Use
the linear observer intermediate's spare alpha for signed defocus sigma.
Apply a bounded separable filter before the display transform, attenuating
weights across depth edges. Keep the existing observer for comparisons.
A 36 mm wide sensor, current vertical field of view, aspect ratio and
aperture set the scale. For focal length f, f-number N, inverse focus
distance D and pixel density P per metre, use sigma in pixels equal to
P f² |1/z - D| / (4 N (1 - f D)). This matches the variance of a disc.
The controller tracks the view ray's local ground-plane intersection with
a 160 ms exponential response in inverse distance. Focus goes to infinity
at the horizon. This is an estimate for looking down at the ground.

Reuse the planet-fixed lattice for filtered slopes from 62.5 to 1.95 mm.
Modulate direct light with a broad azimuth term inspired by
[Dumont et al.](https://acp.copernicus.org/articles/10/2507/2010/).
Use geometric blade coverage for short-range occlusion, diffuse reflected
fill from the pack and resolved cylindrical shading on wide stalks.
Compare backlit wind against [Joanna Wheeler's sunset photograph](https://unsplash.com/photos/the-sun-is-setting-over-the-snow-covered-ground-VA3kUxuSNPs).
Only redistribute the beam component of airborne drift. The phase
parameters are artistic estimates. Neither source is a numerical fit or
a matched Utah capture.

## Alternatives and limits

A uniform blur would remove detail in the intended focus plane. Full
aperture sampling would require more visibility samples. The two existing
blur passes bound cost but cannot resolve hidden backgrounds, transparent
flakes, true bokeh or arbitrary focus subjects. The near illumination
terms are local estimates. Snow has no displaced silhouette, stem
occlusion depends on visible depth and reflected fill lacks local
shadowing. Test other weather, exposed slopes, occlusion edges, moving
foliage, budget and a matched real camera before promotion.
