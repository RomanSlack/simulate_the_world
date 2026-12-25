# ADR 0102: Hero leaves use blade coordinates in whole micrometres

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** micro-plant, grass (later promotion), flight-camera (hero target)

## Context

ARCHITECTURE section 3 asks for nested local frames in B5 and B6. An f32 position in metres from the camera's 1 km anchor resolves about 60 um, larger than a cell. Cell indices must also be integers (hard rule 3).

## Decision

1. A hero leaf is addressed by its ground cell (face, i, j at level 32 finest units) and a seed hashed from it.
2. On the leaf, position is `(whole micrometres along, fraction, micrometres across, height)`. Lattice indices are integer division of the whole part, so they are exact on every GPU.
3. Each frame the CPU finds the leaf point nearest the camera in f64 and publishes the tangent frame there. All shader maths happens in micrometres in that frame. Nothing larger than the viewed distance is ever subtracted in f32.
4. The curved leaf is unrolled analytically (constant curvature), written so that no large terms cancel.
5. One height field covers every scale. Detail fades to its mean as it falls under two pixels (ADR 0010), so there is no swap between representations during the zoom.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Cell meshes from mesh shaders | Needs a swap at the B5 to B6 border and a geometry pool; the height field covers the whole range to 0.12 mm |
| Displaced tessellated leaf | Hairs and pores overhang; the march already handles both |
| Full SDF volume with mesophyll | Needed for cutting into the leaf or for light from below; the next step inward |

## Consequences

One leaf at a time. The zoom needs no asset and no memory beyond one uniform buffer. Every pixel the leaf covers pays for a ray march, so cost peaks when the leaf fills the view.

## How we would know we were wrong

The full-view cost stays above the layer's slice after optimisation, or the next scale (chloroplasts inside a cell, 1 um) cannot be expressed as a height field.
