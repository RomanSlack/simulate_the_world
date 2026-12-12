# ADR 0037: Clouds publish a sun-transmittance map; lighting applies it to the sun term

**Status:** Accepted (2026-12-12, lead under owner delegation; near cascade only if the owner-view A/B shows 94 m softness)
**Date:** 2026-12-12
**Affects:** clouds (new output and pass), lighting-gi (reads it; one resource id changes), apps/stw (wiring). All consumers of `light.sun_vis` get cloud shadows unchanged: terrain resolve, trees-conifer stand, trees-broadleaf, grass, snow-ice, water-lakes, water-rivers.

## Context

- **The gap.** The owner view shows a cumulus field over the Wasatch with no cloud shadows on the ranges. In real afternoon photos of the same range, moving cloud shadows are one of the strongest cues. The cumulus from above (gallery 1192) has the same gap. This is clouds-0016, and it was named in clouds-0012.
- **Most of the plumbing already exists.**
  - lighting-gi's `lighting.sun` already multiplies `light.sun_vis` by a cloud term read from a provisional input: `lighting.cloud_transmittance_input` (`R16Float`, linear filtered).
  - The input is placed by a `CloudMapping` (centre, axis_u, axis_v, half_m) passed in `SunFrame::cloud` (`layers/lighting-gi/src/sun.rs`, `sun_vis.slang`, flag `flags.z`).
  - The app passes `cloud: None` today, so the term is 1.
  - Every surface shader that lights with the sun already applies `light.sun_vis`.
- **What is missing.** Something that fills that input from the actual cloud field.
- **Budget.** The clouds README's split already holds `clouds.shadow` 0.10 ms. Clouds now cost 2.41 ms at the owner view on the L40S, after clouds-0011 took them from 5.38 ms.
- **Geometry.** Afternoon Wasatch cumulus bases sit near 4.0 to 4.5 km MSL in summer, and the summits are at 3.0 to 3.6 km. Every receiver in the Valley View scenes is below cloud base, except a cap cloud on a summit, which is rare.

## Decision

1. **Output.** `clouds` publishes `clouds.sun_transmittance` (`ResourceId::Shared`):
   - A 1024 x 1024 `R16Float` texture: the transmittance of direct sun, `exp(-tau)`, along the sun ray through the whole cloud shell, so cloud above any receiver below cloud base counts.
   - Sun-space orthographic: the axes are perpendicular to the sun direction, so every point on one sun ray maps to one texel. A receiver's height does not matter while it is below cloud base.
   - Centred on the camera and snapped to whole texels, so shadows do not swim as the camera moves.
   - Half-width 48 km, about 94 m per texel, linear filtered. That is about 10 to 30 texels across a 1 to 3 km cumulus shadow. The penumbra of a cloud edge at 3 km is about 30 m, so the map's softness is set by texel size, not physics, until the second cascade (below).
   - Outside the map the term is 1. That is acceptable at 48 km at first: the farthest Valley View range is about 40 km away.
2. **Placement.** Each frame `clouds` also publishes, on the CPU, the mapping of the texture it wrote: centre (f64 ECEF), axis_u, axis_v, half_m. This is lighting-gi's existing `CloudMapping`; the app copies it into `SunFrame::cloud`.
3. **Lighting.** lighting-gi reads `clouds.sun_transmittance` instead of `lighting.cloud_transmittance_input`: the constant changes, the binding and shader do not. Without clouds, lighting imports its white 1 x 1 map under that id, as today. Graph order follows from the resource: `clouds.shadow` writes it, `lighting.sun` reads it.
4. **Cost.**
   - **Pass.** `clouds.shadow` (compute) marches the texture-backend density (`cl_column` and `cl_density_col`) along the sun ray at the texel's footprint. Octaves finer than about 2 texels fade out, which makes these samples cheaper than the march's.
   - **Steps.** 24 to 32 steps through the shell. At golden hour (sun at 10 degrees) the slanted path through the shell is about 50 km, and the columns are refetched along it.
   - **Rebuild.** The map is rebuilt into a back buffer in slices over 16 frames. The mapping and texture swap together when a rebuild completes, so there is never a mix of two sun directions.
   - **When.** A rebuild starts when the camera moves by more than 1/8 of the map, when the sun moves by more than 0.1 degree, or when clouds evolve (see the dynamics task). With a static field and a static camera the steady cost is zero.
   - **Target.** At most 0.10 ms p99 on the L40S.
5. **Tests.**
   - CPU reference: `clouds::sun_transmittance(x)` from `density.rs` along the same ray.
   - GPU map vs CPU within 0.02 absolute at texel centres, the tolerance already in the clouds README.
   - Shadow position: measured on 3 clouds against the sun direction and cloud base.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Beer shadow map (`Rgba16Float`: front depth, mean extinction, max optical depth), as in the clouds spec | Needed only for receivers inside or above cloud (a cap cloud on a summit, light shafts, cloud self-shadowing reuse). All Valley View receivers are below cloud base. Later, when one of those needs it; the contract extends from R to RGBA. |
| Two cascades now (20 km at 20 m, 200 km at 200 m) | lighting's input is a single map today. A second cascade is a contract change in lighting-gi's shader. One map at 94 m shows the shadows first; add the near cascade when the A/B shows the softness. |
| Sun march per screen pixel inside `lighting.sun` | About 2 M pixels x 24 steps every frame, against 65 k texels x 32 per frame for a sliced map: roughly 25x the samples. It would also put cloud density code inside lighting-gi. |
| Clouds write `light.sun_vis` directly | Reaches into lighting's output; breaks the min(opaque) x cloud composition that lighting-gi owns (its Decision 1). |
| Analytic column optical depth from the ERA5 snapshot only (no noise) | Shadows of 28 km cells, not of individual cumulus. The visible gap is individual cloud shadows. |

## Consequences

- **Every consumer gets cloud shadows with no code change.** That covers terrain, stands, broadleaf, grass, snow and water, through `light.sun_vis`.
- **New contract.** clouds owns `clouds.sun_transmittance` and its mapping; lighting-gi changes one resource id; the app passes the mapping.
- **Moving clouds** (the dynamics work that follows) cost rebuilds. At 16 frames per rebuild, a cloud moving at 10 m/s shifts its shadow about 3 m between rebuilds at 60 fps, far below a texel. Wind speed sets no extra cost.
- **Not covered:** shafts in the clear air (`atmosphere` would sample this map: a later request), the drop in diffuse skylight under a cloud (`light.sky_vis` and cloudy sky irradiance: separate), and receivers above cloud base.
- **VRAM:** two 1024^2 R16F textures, 4 MB.

## How we would know we were wrong

- **Position.** Shadows measured on 3 clouds miss the position predicted from sun direction and cloud base by more than 1 texel (94 m) plus the cloud's edge width.
- **Cost.** `clouds.shadow` p99 over 0.10 ms on the L40S, or rebuild latency visible as a shadow that lags its cloud.
- **Softness.** The owner-view A/B shows shadow edges as blurred blobs next to photos (the 94 m texel). The near cascade then comes forward.
- **Wrong receivers.** Receivers above cloud base appear in a target scene: cap clouds on the Wasatch summits on a photo day. The beer shadow map then comes forward.
