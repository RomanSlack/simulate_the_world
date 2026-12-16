# ADR 0009: Surface noise is 3D, evaluated at the planet-fixed base-surface point

**Status:** Accepted (2026-12-10, claude-lead under standing delegation; evidence in procgen-core-0009: max normal kink 1.9e-6 deg vs 42.7 deg for 2D, GPU/CPU within 3.8e-7, 1.09e10 evals/s, S7 consistency 0.007%). Condition: vertices shared between nodes are evaluated from the canonicalized integer vertex (face, I, J) so both nodes pass bit-identical inputs; otherwise heights differ by about 30 um at a 64 m node.
**Date:** 2026-12-10
**Affects:** `procgen-core` (noise contract), `terrain`, `planet-shape` (supplies the point), `soil`, `ecology` and every layer that samples a noise field on the surface; `clouds` (may share the function)

## Context

`procgen-core-0007` made the 2D cube-face noise continuous across all cube edges (value jump 1.7e-15), but the surface normal still kinks there: median 3.4, p99 22, max 43 degrees on an 11-octave terrain of median slope 0.25. Cause: lines of constant face parameter bend by up to 30 degrees where they cross an edge, under every separable cube projection, so a field that is C1 in face parameters is not C1 on the sphere. Visible as a crease along all 12 edges (gallery 250, left). The Dive crosses the face 4 / face 2 edge 233 km north of the valley.

`procgen-core-0009` measured the options on the 0007 terrain (`layers/procgen-core/examples/seam_kink_options.rs`, 24,000 edge points; gallery 251):

| Option | Kink median / p99 / max (deg) | Other numbers |
|---|---|---|
| 2D face noise (0007, baseline) | 3.4 / 22.4 / 42.7 | rms on cube edges 1.18x interior (every octave's mid-cell line lies on the edges); rms slope near a corner 1.21x a face centre, directional ratio 0.78 |
| Blend the two face charts in a band (per octave or fixed band) | 0 / 16.5 / 34.2 | fixed band loses 20% of rms mid-band; per-octave 0.5 wavelength band 1.6% |
| Shear-aware warp of the face coordinates near edges | 0 / 16.5 / 34.2 | fixes the middle of edges only: the 30 degree shear at a cube corner cannot be corrected while keeping the perpendicular edge fixed, and 2D corner cells are C0 only |
| **3D lattice noise at the planet-fixed point** | **0 / 0 / 1.9e-6** (acos floor), incl. 768 points in all 8 corners | rms on edges 1.01x interior; corner/centre rms slope 1.006, directional ratio 1.02; S7 height-consistency 0.007% of a cell (2D: 0.415%); zero-mean bias 0.0017; GPU = f64 within 3.8e-7 on two devices; 1.09 x 10^10 octave evaluations/s (2D 1.46 x 10^10, target 5 x 10^9) |

## Decision

1. Fields defined on the planet's surface (terrain height detail, soil and ecology noise, anything sampled on the ground) use `procgen-core`'s 3D noise `gnoise3`/`fbm3`, not the 2D face noise.
2. The input is a point in planet-fixed (ECEF) axes, as i32 units of 2^-8 m plus an f32 sub-unit offset (`LatticePoint3`). For a surface field it is the **base-surface point** under the vertex: `planet-shape`'s ellipsoid point at h = 0 (not the displaced point), so every layer samples the same field at the same place and heights do not feed back into their own noise.
3. On the GPU the point is formed without absolute f32: the node anchor's base point is rounded to integer units on the CPU in f64; each vertex adds `planet-shape`'s cancellation-free `rel_offset` (relative error 4.8e-7 of the offset, `planet-shape-0004`) expressed in ECEF axes, split into integer and fractional units. `planet-shape` exposes that offset in ECEF axes (an anchor basis equal to the identity, or a second output); this is the contract change on its side.
4. `terrain`'s `terrain_height(p: LatticePoint, ...)` keeps its face lattice point for data reads and gains the 3D point (or the anchor and offset that produce it) for its octaves.
5. The 2D face noise is deprecated for surface fields and is deleted once this ADR is accepted, unless a layer names a parameter-space use first. Nothing outside `procgen-core` uses it today.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep 2D face noise, accept the kink | 43 degree creases along 12 edges, one of them on the Dive path |
| Blend charts or warp coordinates near edges (measured above) | Leaves up to 34 degrees at the 8 cube corners; blending also changes statistics in the band |
| `terrain` blends normals from both faces along edges | Cosmetic: shading hides the crease but geometry, slope-driven decisions (talus, snow, vegetation) still see it; same corner problem |
| A non-separable cube map with orthogonal edge crossings (`planet-shape`) | Would change the key-to-position mapping every layer already uses; no such map was shown to exist with S2-compatible keys |
| 3D simplex noise instead of a cubic lattice | Fewer corners (4 vs 8) and likely faster, but the skewed lattice needs a non-integer cell choice (division by 3); kept as the fallback if throughput ever binds |

## Consequences

- No seams, no corner special cases and uniform wavelengths in metres for every surface field; the 2D lattice-anisotropy question (procgen-core open question 4) disappears for them.
- S7's lattice-aligned mesh-sampling residual disappears (0.415% to 0.007% of a cell), because the noise lattice is no longer aligned with the mesh.
- Each surface sample needs a 3D point. Two nodes sharing a vertex compute it from different anchors, so their heights can differ by slope x 4.8e-7 x node size (30 um for a 64 m node at slope 1, about 2e-4 px when that node fills 500 px). Terrain stitching must tolerate that, or compute the integer point of a finest vertex exactly (emulated double; cost to measure).
- A 3D octave costs 8 hashes instead of 4 (no seam branches): 1.34x the 2D cost, 1.09 x 10^10 octave evaluations/s on the reference GPU, 2.2x the 5 x 10^9/s target.
- The 3D field repeats every 2^32 units (16,777 km), more than the planet's diameter: invisible.
- `clouds` can use the same function (its README, open question 6, anticipated moving 3D noise here).

## How we would know we were wrong

- A terrain draw shows cracks or shimmer at node borders traceable to the anchor-relative 3D point (open question 13 in the procgen-core README).
- 3D octaves become the frame-time bottleneck of terrain generation (then simplex, or per-dispatch octave seeds, before reconsidering 2D).
- Statistical artefacts of the cubic 3D lattice (axis-aligned ridges of ridged octaves) become visible on the ground.
