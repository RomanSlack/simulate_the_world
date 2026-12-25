# ADR 0131: Winter plants, one snow load and one leafless state

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** snow-ice, shrubs, trees-broadleaf, trees-conifer, apps/stw

## Context

In snow the scene fell apart plant by plant. Near shrubs were switched off, far oak kept its June
green, leafless cottonwoods were stumps without twigs, and mapped conifers carried snow as one even
pale film. Intercepted snow fell to zero two days after a storm along a straight line. Snow in shade
came out several times bluer than in photographs, because it was lit by the sky alone.

## Decision

1. **One load.** `plant_snow.x` is the white share of the plants, `exp(-age / 2.4 days)`
   (`stw_snow_ice::intercepted`, twin in `snow.slang`). The mass falls as in Roesch et al. 2001,
   `max(0, T - 270.15 K) / 1.87e5 + u / 1.56e5` per second, which is 1.6 days at -3 C or colder and
   1.1 m/s in the canopy, and the white share goes as mass^(2/3) (Pomeroy et al. 1998). Two thirds
   are white after a day, a third after two and a half, nothing visible after ten.
2. **Shedding is per piece.** Every shoot, bough and pad compares the load with its own integer hash,
   so a tree goes from white to patchy to bare. Nothing fades evenly.
3. **One leafless date.** `trees_broadleaf::pass::leaf_off` also bares Gambel oak, maple and
   chokecherry, near (shoots of 3 mm, about 2% dead leaves kept) and far (grey-brown canopy that hides
   the ground by the optical depth of its twigs). Sagebrush keeps its leaves and holds pads of snow.
   Rabbitbrush turns straw-coloured.
4. **Snow on conifers sits on the upper, outer face of each bough** of the mapped trees, and the
   undersides stay dark. Beyond the distance where boughs resolve, `SEEN_LOAD` 0.28 (tuned by eye) of
   the load shows, the same for the mapped trees and the stand's statistics.
5. **Shaded snow sees the snowy land around it** (`snow_sky_factor` in the resolve): the part of its
   sky that terrain hides, and the ground below a slope's horizon, reflect sun and sky at 0.35 (0.55 made shade near white); the ground in the slope's own shadow gives no sun.
   Beside a grass blade, where the depth normal is the blade's, the plain sky share stays.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Temperature and wind history per tree | The field stores the age of the last snowfall only. Next step: feed the hourly wind and air temperature into the same exponential |
| Snow as displaced shells on the crowns | Costs a second surface per plant. Pads and caps in the plant's own shading carry the look at a metre or more |
| Raise the blue balance of the camera instead of (5) | Hides a missing light, and would tint sunlit snow |

## Consequences

Near shrubs now cost their pass in snow too. Any plant that wants to be right in winter reads
`plant_snow` and `leaf_off` and uses its own hash. 0.35, the twig counts and the shoot colours of
species without a measured spectrum are estimates.

## How we would know we were wrong

A dated photo pair, one and ten days after a storm, in which crowns lose their snow evenly or much
faster than this. Shaded snow whose red to blue ratio leaves the 0.4 to 0.75 range of the winter
reference photos under a clear sky.
