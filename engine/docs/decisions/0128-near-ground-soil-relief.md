# ADR 0128: Bare ground near the eye is baked relief, marched per pixel

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** terrain-micro, app.surface_resolve, grass (the ground between blades), ground-litter

## Context

Within about 50 m the ground between plants was a flat plane with a noise colour. Soil has clods, gravel, shrinkage cracks, crusts and prints, each with a lit and a shaded side and a contact shadow. `terrain_micro.detail` (`--micro`) evaluates its grain function on every march step of every pixel, so its cost grows with every feature added: 1.5 ms p50 for one talus recipe on the L40S, and it stayed off by default.

## Decision

1. A generator (`shaders/include/soil_gen.slang`) gives height and reflectance as a pure function of integer cell address, region seed and 16 soil parameters. A feature under a few texels gives way to its mean colour.
2. It fills planet-fixed tiles of 64 x 64 texels around the camera: 8 clipmap levels, texel 0.49 mm to 62 mm, 2048 texels a side, at most 128 tiles a frame, coarse levels first. A level finer than the camera height can use is not baked.
3. `soil.detail` marches each view ray through that relief and finds the normal, the relief's own sun visibility and its sky visibility. It publishes `soil.surface` and `soil.material`. The surface resolve lights them with the engine's sun and sky and mixes them in by bare share, full to 26 m and gone at 56 m.
4. The parameters come from the soil survey (gNATSGO map units at 30 m, NRCS surface horizons, official series colours), built by `layers/terrain-micro/tools/soil_map.py` into `derived/soils/aoi-v1.bin`. Outside the map one mean loam is used.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Evaluate the generator per march step (`--micro`) | Cost grows with richness; 20 to 70 evaluations per pixel measured there |
| Normal map in the grass canopy pass | No parallax, no contact shadow, no silhouette; absent where no grass grows |
| Tessellated geometry | Millimetre triangles over 56 m; the relief is a few centimetres high, 12 at most on the largest stones |

## Consequences

268 MB of video memory for the tiles. The grass keeps the colour of littered ground (blind review preferred its thatch to a bare soil there): soil only lights and shades it. Wanted from the grass's contract: the foot light and thatch share it already computes, so nobody has to infer them. Relief does not write depth, so a blade's foot can sit a few centimetres off the drawn soil, up to 12 cm on the largest stones. Loose stones to 25 cm on soil are part of the relief (no other pass draws them there); talus and larger blocks stay with `boulders`, litter under trees with `ground-litter`.

## How we would know we were wrong

The mean of the relief drifts from the ground beyond 56 m (`soil-lab` prints it), tiles pop in at walking speed, or the pass costs more than 1.5 ms p50 at 1080p.
