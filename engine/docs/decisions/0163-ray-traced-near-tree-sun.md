# ADR 0163: Hardware rays for the sun shadows of near broadleaves

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** trees-broadleaf, render-core (device features), apps/stw (one multiply in the resolve)

## Context

The shadow of a near tree comes from a sun depth map: 25 cm texels with leaves enlarged to
42 cm, or 2.7 cm texels within 28 m in ADR 0135. A crown's shadow is made of gaps between
single leaves, each blurred by the sun's own size (0.533 degrees, 9 mm per metre of distance).
A map has one depth per texel, so it cannot hold the leaves behind the first one, and a filter
has to guess the rest.

Spike S11 (2026-12-11) rejected ray queries for the whole landscape: 230,000 instances were
written on the CPU at every rebuild (54 to 209 ms), a moving grass structure cost 16 to 21 ms,
and memory was 427 to 901 MB. Tracing itself was cheap (0.5 ms). It asked to reopen the
question for a case without those costs. Near broadleaves are one: a few hundred instances of a
few crown shapes, which do not change shape.

What the pinned stack can do (checked 2026-12-24):

| Part | Finding |
|---|---|
| wgpu 31.0.1 | `EXPERIMENTAL_RAY_QUERY` with bottom and top level structures and compaction; needs an unsafe consent token |
| naga 31.0.1, WGSL | `enable wgpu_ray_query` works in every stage |
| naga 31.0.1, SPIR-V input | no OpRayQuery, so Slang cannot be used for this one shader (exception to ADR 0001) |
| structures | no refit exposed, so leaves that flutter would need full rebuilds |
| pod 3, driver 595 | VK_KHR_ray_query and VK_KHR_acceleration_structure reported |

## Decision

`STW_SUN_RAYS=1` (off by default) asks for the feature. Without the flag, or on a GPU without
ray queries, nothing is created and the sun map works as before.

1. Broadleaves whose stem is within 100 m of the camera (`STW_SUN_RAYS_M`) leave the sun map
   and are traced. All other casters (conifers, shrubs, farther trees) stay in the map, so the
   two results multiply and nothing is counted twice.
2. One structure per crown shape for its leaves (two triangles per leaf, every leaf, the
   species' real size) and one for its wood, built when a tree of that shape first comes near,
   then compacted. The top level is rebuilt only when the set of near trees changes.
3. `trees_broadleaf.sun_rays` traces 4 rays per pixel (`STW_SUN_RAYS_N`) over the sun's disc,
   for every pixel the sun map covers. TAA averages them over frames. The result is the share of
   the disc that is seen. The resolve multiplies it into the sunlight.
4. The receiver decides where a ray starts. Ground, grass and wood count blockers from 2 cm on.
   A leaf counts them from 0.36 to 0.92 m on, because its own shading already holds the leaves
   beside it.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Multiply into `light.sun_vis` | grass takes the brightest of nine neighbours of it, which removes noisy shadows |
| All trees | S11's costs return with the instance count |
| Compute BVH over leaf clusters | only needed where the hardware or wgpu cannot; not tried |
| Raw Vulkan through wgpu-hal | gives refit, at the price of a second path with its own synchronisation |
