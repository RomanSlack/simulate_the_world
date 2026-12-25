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
| ADR 0135's 2.7 cm map | the better default today: see Measured. Rays serve as its reference |

## Measured (RTX 4090, shared, 1920 x 1080, 4 rays, p50)

Merged code, warm 400, one run each, map and rays from one binary. "Net" is both passes with rays
less the map alone; the resolve's 3 x 3 mean adds 0.01 to 0.04 ms more.

| View | `trees_broadleaf.sun`, map only | with rays | `trees_broadleaf.sun_rays` | Net | Trees, structures | Memory built, compacted |
|---|---|---|---|---|---|---|
| Under a cottonwood, noon | 0.069 ms | 0.045 ms | 0.997 ms | +0.97 ms | 36, 26 | 309, 169 MB |
| The crown's edge from outside | 0.205 ms | 0.168 ms | 0.560 ms | +0.52 ms | 36, 24 | 288, 158 MB |
| Trees from 100 m on, reach set to 250 m | 0.335 ms | 0.205 ms | 0.320 ms | +0.19 ms | 114, 40 | 578, 315 MB |

- With 2 rays the view under the crown costs 0.509 ms instead of 0.997. Its picture was not judged.
- Building all structures of a view, in one frame: 64 to 232 ms on the CPU, 261 to 754 ms from
  submit to done (4.0 to 8.2 million triangles, pod under load).
- The map's own times move with the pod's load: 0.307 ms for the first view in an earlier run,
  0.069 ms in this one. The rays cost more than the map in every run.
- The reference card (RTX 4070 SUPER) has not been measured.

Blind reviews against the merged 25 cm map: rays won 4 of 6 (all four at noon under the crown or
at its edge), lost 1 very narrowly (low sun: fewer small sun patches), tied 1 (trees from 100 m
on). The first version had grain in the soft edges. An R2 sequence per pixel and a 3 x 3 mean
that respects depth removed it: the critic saw none at double size.
At the owner view and the valley-trees view no broadleaf stands within 100 m, so rays do
nothing there.

### Against the fine map of ADR 0135

ADR 0135's 2.7 cm map is in the swarm branch since 217f5607 and is the real rival. One binary, one run each:

| View | `sun_near` + `sun`, map only | the same with rays | plus `sun_rays` | Blind |
|---|---|---|---|---|
| Under a cottonwood, noon | 0.293 ms | 0.051 ms | 0.995 ms | rays, modestly (whole picture); rays, small to moderate (crop) |
| The crown's edge from outside | 0.616 ms | 0.175 ms | 0.559 ms | map, fair: its edge keeps leaf sized flecks |

- So rays cost 3.6 times the map under a crown and 1.2 times at its edge, for a small gain in one
  view and a loss in the other. That does not carry a default.
- 4 rays are enough: against 64 rays the picture differs by 0.75 of 255 levels under the crown and
  0.26 at its edge after a 4 pixel blur (3.56 and 1.40 in full detail). So noise did not lose
  the edge view. The map differs from the rays by 28 and 4.6. That does not prove the map
  wrong: the 64 rays use the same resting leaves, while the map's leaves are fewer, larger and
  move with the wind. Which of these makes the difference was not separated.
- Noise in motion: from frame 400 to 404 with a still camera the crop changes by 3.93 levels with rays
  and 2.24 with the map. A moving camera was not tested.
- Owner view: rays on against off differs by 0.33 levels, off against off by 0.30. No effect.

## Consequences

- Shadows follow single leaves, with the sun's own softness, and cost grows with pixels, not trees.
- The first tree of each shape costs a hitch when it comes near. Building ahead on a thread, or
  at load, must come before this is a default.
- Wind moves the drawn crown but not its shadow. Next: tilt each instance with its stem's sway,
  which only rebuilds the top level.
- A tree changes method where it crosses 100 m, in one frame. The critic saw no difference in shade
  between the methods from 100 m away, but no walk across the line was filmed.
- `near_tree_sun` and the rings past the map are both faded to 1 and multiplied, so some sun leaks
  through where they meet (port-light). `light_shares.slang` there takes the traced share unfaded.
- `shrubs.surface`, the conifer stand, water and snow glints read `light.sun_vis` alone and do
  not see these shadows, as they do not see the sun map's (agree-shadows, 2026-12-25).
- Conifers and shrubs come next only if their needles fit in memory.

## How we would know we were wrong

Reject if the fine map of ADR 0135 looks the same in a blind review at a third of the cost, if
the pass costs more than 1.0 ms p99 on the reference machine after tuning the ray count, or if
the soft edges crawl when the camera moves.

## State of the code

The numbers and pictures come from two builds: swarm/raytrace on e08097b99, and branch
`swarm/raytrace-on-plant-shadows` (2fa0e2290, for the comparison only, do not merge). The last merge
of the swarm branch (217f5607) into swarm/raytrace has not been built: clippy read the tree crate and
found one lint, since fixed, and stopped before the app. Before a merge: build the app,
run the crate's tests, compare flag off with the swarm tip.
