# ADR 0107: Alpine ground from a landform field

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** ecology (owner), app resolve (binding 38), grass, trees-broadleaf placement, water-lakes data

## Context

Above about 2,800 m the Wasatch basins are glacier-polished slab, talus, sedge and forb turf, tree islands and late snow. The engine drew one smooth brown surface there: the ecology map says "sparsely vegetated" or "meadow" at 30 m, terrain-micro's rock starts from slope alone, and no layer decides where stone ends and turf begins. Nine solved photo poses at Cecret Lake (`bench/alpine`, [goal](../goals/alpine-basin.md)) show those edges at every distance from 1 m to 2 km.

## Decision

1. **One field decides what the ground is.** `stw_ecology::alpine::bake` derives eight weights from the terrain height and the 30 m July albedo on a 4 m grid of 8.2 km around a fixed 1/40 degree lattice point: rock score, talus, snow persistence, wetness, zone, ice flow direction (two) and plant cover. Plant cover comes from the red reflectance of the July composite (0.18 bare to 0.06 covered); height roughness at 4 m tells bedrock from scree. The grid is laid out in ellipsoidal metres, the same as the shader's plane. The grids of all anchors share one planet lattice (688 cells north and 528 east per anchor step at 40 N), so a tree island never depends on which anchor the camera is near. It is a function of (anchor, terrain, albedo), never of the camera. A distant ring (32 m cells over 33 km, lattice 1/10 degree) carries the same weights from 4 km out to 11 to 16 km, so a peak keeps its ground when the camera leaves it; a test holds the means of the two grids within 0.08.
2. **The zone fades in from 2,760 to 2,920 m** (ellipsoidal). Mount Olympus (2,751 m) stays outside. Ground from 2,560 to 2,660 m upwards also belongs to the zone where terrain above 2,960 to 3,060 m stands within 1.5 km: valley ice scoured those floors (Lake Blanche, view-lake).
3. **The shader adds planet-fixed detail** below 4 m (`shaders/alpine.slang`): three joint sets, striations along the ice flow, lichen, three block sizes of talus, turf, sun-cupped snow. Outcrops end on joint blocks, with rubble along their foot. Reflectances are the measured medians in `docs/research/measured-optics.md`.
4. **Crown cover comes from the same albedo, read with the rock score.** A 30 m pixel is a mix of crowns (green 0.055) and what lies between them: turf (0.084) or slab (0.135). Woodland over slab and plain meadow share one colour, so the lidar rock score decides which it is. Tree islands and shore shrubs keep out of water and off slab.
5. **`Field::mix` is the CPU twin of the edges.** Grass keeps its roots off slab, talus and snow with it, and takes its sedge profile on the turf. Tree islands use the same field. Wildflowers use it too: no roots on slab, scree or snow.
6. **Lasting snow follows a threshold that rises with the day of the year** (`snow_threshold`), periodic over the year. It is separate from snow-ice, which owns fallen snow and storms. The summer knots give the snow area of the median year 2016 to 2026 in Sentinel-2 (8.6 km2 above 2,900 m on 15 June, 0.04 on 15 July); the snow-rich years 2019 and 2023 have their own, set by eye on photos.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Classify from 30 m land cover | Slab, turf and talus alternate within 10 m in every photo |
| Classify from slope alone | Polished slab lies at 0 to 25 degrees, the same as the turf beside it |
| Real block geometry for talus | The boulders lane builds it; the talus weight is there for it to use |

## Consequences

- Costs about 44 MB of GPU memory for the near grid and 11 MB for the ring, each only once there is alpine ground in its reach (one texel before), and one bake per 2.8 km (near) and 11 km (ring) of travel, on workers. The first frame waits for the near bake, a still for both, live the ring appears when it is ready; the log prints their milliseconds.
- Ground lower than the lowest alpine ground is left out by its height, before any texture is read (`alp_reaches`).
- The edges exist twice, in Rust and in Slang. A change to one needs the other.
- Layers that place things above 2,760 m should read `Field::mix` rather than slope.

## How we would know we were wrong

The slab, turf and talus shares in the photo poses (hand-labelled) differ from the render by more than 15 percentage points, or the resolve cost of a full-screen alpine view passes 0.6 ms on the reference GPU.
