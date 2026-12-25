# ADR 0098: Cumulus as a dome displaced by cellular puffs, reconstructed at full resolution

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `clouds` (density, march, reconstruct, composite, snapshot reading), `pipeline/clouds` (one derived map), `apps/stw` (two camera fields, snapshot choice)

## Context

Valley View clouds read as soft blobs. Four causes, found one at a time on the L40S:

- The billow octaves were ridged outward (`0.8 - |n| / 0.3`): creases pointed out of the cloud and bulges in, the reverse of cauliflower.
- The boundary-layer snapshots gave cumulus an 800 m layer. Domes over about 1 km wide were cut flat at the layer top.
- The march runs at half resolution and its history was bilinearly resampled every frame at that resolution, which blurs all detail under about 4 pixels.
- Broken high cloud used the opaque ice sheet, seen as blocky grey steps through a 15 degree lens.

## Decision

1. **Puff volume.** A 128^3 RGBA8 tileable volume holds three cellular octaves (8, 16, 32 cells per period) of round bulges, `1 - d^2 / R^2` to the nearest feature point, from integer hashing. Three fetches give nine octaves (1600 to 6 m), eight used, where the old billows took eight fetches.
2. **Shape.** The distance to a smooth convex dome is the smallest over three tangent planes, and the puffs displace that surface. Towers lean with the wind shear. The base is flat and lifts where lobes part. Skin is about 25 m on towers and widens to about 250 m on scraps and between small puffs; scraps are also thinner.
3. **Depth.** Layer 0 of `-blcu` snapshots is at least 2.6 km deep when read. ERA5 cover and base do not change.
4. **Light.** The puff value at the sample also shades it: creases get less diffuse and sky light than crowns. Height for the base shading is measured in the cloud's own depth, and the lower part of a thick cloud gets about half the light, because the ground it sees is in its own shadow. Flanks with little cloud toward the sun are lit at any height.
5. **Full-resolution history.** Each frame marches one sub-pixel of every 2 x 2 block, and radiance, depth and history are kept at full resolution in the unjittered camera, resampled with a 5-tap Catmull-Rom filter.
6. **Cirrus.** High cloud with cover under about 0.5 to 0.9 becomes a thin fibrous sheet, optical depth at most 0.35 before the fibre pattern.
7. **Ridges** (option C of ADR 0041, for the 1 to 16 km field only). `pipeline/clouds/orography.py` writes terrain height over its 40 km surroundings around the Wasatch. It lowers the coverage threshold of convective layer 0 by 0.4 noise units per km.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Invert the old billows | Eight fetches, and `abs` of band-limited noise gives curved creases but not round heads |
| March at full resolution | About 4x the most expensive pass |
| Zero-mean 16 to 64 km octaves (clouds-0022) | Rejected by its scorecard: 300 km block correlation fell from 0.449 to 0.245. Random organisation puts cloud in the wrong place; terrain at least puts it over the real ridges |

## Consequences

- The ridge term is not in the calibration: a node's generated cover can now differ from ERA5's near high terrain. The orbit scorecard has not been rerun.
- Radiance, depth and history targets are four times larger.
- The parity kernel has no ridge map; CPU and GPU agree with the ridge term at zero.

## How we would know we were wrong

- The orbit scorecard's block correlation or 60 km cloud fraction gets worse with the ridge term.
- Ghost trails behind cloud edges in flight, from the longer full-resolution history.
- On the reference RTX 4070 SUPER the march costs more than the old one. So far only shared-GPU L40S medians exist.
