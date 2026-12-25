# ADR 0095: Foothill thickets own the canopy up to 6 m, and shrubs near the camera are leaves

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `shrubs`, `trees-conifer` (stand weight and near instances), `trees-broadleaf` (Gambel oak instances, target surface), `apps/stw` (resolve, wiring). Amends ADR 0031 (points 1 and 3).

## Context

ADR 0031 gives the 3 to 6 m lidar class to `shrubs` only in oak, maple and mahogany communities. Most of the band below 2,150 m that vv014 shows as one continuous oak and maple quilt is mapped as mixed conifer (LANDFIRE BpS, a potential vegetation map), so the conifer stand drew over it. The lidar there has 0.20 shrub, 0.26 at 3 to 6 m and only 0.10 over 6 m. Three layers also drew the same plants near the camera: this layer's crowns, conifer instances, and Gambel oak instances in another hue.

The valley floor had no sagebrush: the lidar box measured a city there in 2013, and the engine draws no buildings.

## Decision

1. **Foothill zone.** Below 2,150 m, fading out by 2,450 m, the 0.5 to 6 m canopy is shrub in every community, and its cover s closes to 1 - (1 - s)^1.8. Outside the lidar box the same closure applies to the thicket communities' own cover. Patches of 32 to 128 m keep their near conifers, by a planet-fixed hash field (`shrub_owns`, CPU only). The far pass draws brush there as well, because the stand painted those patches as flat green; far conifers among the brush are not drawn yet.
2. **Contract.** `shrubs.surface` alpha above 1 means "alpha - 1 of the stand's weight here is shrub". The resolve scales the stand by 1 - saturate(alpha - 1). Alpha of 1 or less keeps its old meaning.
3. **Conifer instances** near the camera are not placed where `ShrubCover::owns` is true.
4. **Gambel oak** is drawn by `shrubs` at every distance. `trees-broadleaf` skips a species another layer claims (`leave`).
5. **Sagebrush steppe.** Where the community is sagebrush, greasewood or salt desert and the lidar has less canopy, this layer draws 16% cover of sagebrush, one plant in four being rabbitbrush. Below 1,480 m a sagebrush community is always steppe, whatever the lidar holds. On ground under about 8 degrees these crowns fade out from 120 to 150 m, where the materials' steppe (ADR 0103) can take over. The sage lane plans grown plants on the same placement, to 300 m.
6. **Near crowns** (`shrubs.near`): a raster pass draws the same lattice crowns as stems and single leaves inside 110 to 160 m (sagebrush 60 to 90 m). It writes `trees_broadleaf.surface` and `vis.depth` after the trees. Each crown changes representation by its own hash, so no crown is drawn twice. Inside 45 to 60 m they also cast into the trees' sun depth map.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Remap the ecology communities instead of a height zone | The right long-term fix: it needs winter NDVI to separate evergreens (ADR 0031, "Not yet") |
| A separate target for near shrubs | One more full-screen target and resolve branch for the same shading contract |
| Ray traced leaves in the compute pass | S14b measured the software tracer at 11x over the budget at 5 m |

## Consequences

- One plant has one owner at every distance in the zone.
- Young firs under 6 m inside the zone are drawn as oak (the bias ADR 0031 already names, now over a larger area).
- The CPU placement reads heights at the cube-sphere's level-22 nodes, so it does not depend on the camera. It takes the terrain shift from them and the shader takes it from the depth buffer, so a few crowns at patch edges exist in one and not in the other.
- Beyond 60 m near leaves cast no shadow map shadow. Their ground shadow there is the compute pass's.

## How we would know we were wrong

A winter image that shows evergreens across the zone, a visible pop at the 110 to 160 m handoff in flight, or a `shrubs` timing group above its ADR 0017 slice on the reference GPU.
