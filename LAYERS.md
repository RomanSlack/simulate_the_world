# Layers of Reality

The master checklist. Every piece of the simulation is a **layer** with its own spec, contract, benchmarks, and maturity level. Swarms claim a layer (or a task inside one) and climb it.

A layer's home is `layers/<id>/`, except the two tools: `bench` lives in `bench/` and `data-pipeline` in `pipeline/` (ARCHITECTURE.md section 10). A layer with no folder yet has not been specced; creating its folder from [layers/_TEMPLATE.md](layers/_TEMPLATE.md) is a valid first task.

## Maturity ladder

| Level | Name | Meaning (all lower levels must also hold) |
|---|---|---|
| **M0** | Named | Listed here. Nothing else. |
| **M1** | Specced | `layers/<id>/README.md` exists: purpose, scale bands, inputs, outputs (contract), metrics, references. |
| **M2** | Present | Runs in the engine as a crude placeholder inside The Dive. Respects the frame budget. |
| **M3** | Measured | Has bench scenes and automated metrics in the scorecard. Regressions are caught by the gate. |
| **M4** | Convincing | Passes blind A/B judging against real reference photos at its primary viewing distance more often than not. |
| **M5** | Indistinguishable | Humans and judges cannot reliably tell it from reality across all scale bands it covers. |

Strategy: **get every layer The Dive needs to M2 first** (crude but complete, all the way down), then climb in parallel. A layer at M4 is worth little if the layer next to it is missing.

Scale bands (see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)): **B0** orbital (1000s of km), **B1** regional (100s of km), **B2** landscape (km), **B3** local (10s to 100s of m), **B4** near (m), **B5** macro (cm to mm), **B6** micro (below 1 mm).

Legend: `[ ]` not started, `[~]` in progress, `[x]` reached the stated level. **Dive** = required for the North Star.

Historical timing snapshot (2026-12-11, see [current status](docs/STATUS.md)): the live Dive app `apps/stw` runs render-core, core-coords, planet-shape, terrain (with measured land albedo), celestial, camera-optics and flight-camera within their slices on the RTX 4070 SUPER (HUD timings with the desktop in use; the exclusive reference gate run is still to do), so those are M2. atmosphere (0.70 ms median above 100 km vs 0.5), lighting-gi (horizon page builds up to 1 ms vs 0.1), clouds (`--clouds`, about 3 ms vs 1.5) and terrain-micro (`--micro`, 8 ms vs 1.5) run in the app but over budget, so they stay M1.

## Foundation

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [x] | `core-coords` | Coordinates, precision, floating origin, time | all | yes | M2 |
| [x] | `render-core` | GPU device, frame graph, visibility, culling, upscaling | all | yes | M2 |
| [ ] | `streaming` | Tile/chunk lifecycle, caches, async generation, VRAM budget | all | yes | M0 |
| [x] | `data-pipeline` | Ingest real Earth data into engine tiles (spec in [pipeline/README.md](pipeline/README.md), not `layers/`) | B0-B3 | yes | M1 |
| [x] | `bench` | Headless runner, camera paths, scorecards, gate (spec in [bench/README.md](bench/README.md), not `layers/`) | all | yes | M1 |
| [x] | `procgen-core` | Deterministic coordinate-seeded noise and hashing, shared by all layers | all | yes | M1 |
| [x] | `world-state` | Persistent changes: event log keyed by address, deterministic replay, bookmarks (ADR 0007) | all | | M1 |

## Planet

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [x] | `planet-shape` | Ellipsoid, geoid, cube-sphere tiling | B0-B1 | yes | M2 |
| [x] | `terrain` | Elevation surface from DEM/lidar plus procedural refinement | B0-B4 | yes | M2 |
| [x] | `terrain-micro` | Rocks, pebbles, talus, erosion detail below data resolution | B3-B5 | yes | M1 |
| [x] | `geology` | Rock exposure and material, [layer spec](layers/geology/README.md) | B1-B5 | | M1 |
| [ ] | `soil` | Soil types, color, moisture, crusts, grains | B2-B6 | yes | M0 |
| [x] | `snow-ice` | Snowpack, snow line, seasonal cover | B0-B5 | | M1 |
| [x] | `water-lakes` | Great Salt Lake, ponds, marsh: shoreline, color, waves | B0-B4 | yes | M2 |
| [x] | `water-rivers` | Jordan River, canyon streams, flow and its animation (network v2, live creeks behind `--rivers`) | B1-B4 | | M2 |
| [x] | `ocean` | Global oceans as seen from orbit and coast | B0-B3 | yes | M1 |

## Sky and Light

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [x] | `atmosphere` | Physically based scattering, aerial perspective, haze | all | yes | M1 |
| [x] | `celestial` | Sun, moon, stars, ephemeris | all | yes | M2 |
| [x] | `clouds` | Volumetric clouds from orbit to inside them | B0-B3 (seen as sky from all) | yes | M1 |
| [ ] | `weather` | Wind fields, precipitation, fog, seasons | B0-B3 | | M0 |
| [x] | `lighting-gi` | Shadows, global illumination, sky light | all | yes | M1 |
| [x] | `materials` | BRDF/BSDF library: rock, soil, leaf, bark, water, fur; procedural surface detail (no flat surfaces, ADR 0018) | B2-B6 | yes | M1 |
| [x] | `camera-optics` | Observers (camera, eye, microscope): exposure, adaptation, glare, lens, depth of field, display mapping | all | yes | M2 |

## Plants

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [x] | `ecology` | Where each plant community grows (elevation, aspect, soil, water) | B0-B4 | yes | M1 |
| [x] | `grass` | Bunchgrasses, alpine grass, sedges, individual blades | B2-B6 | yes | M2 |
| [x] | `shrubs` | Sagebrush, rabbitbrush, Gambel oak thickets | B2-B5 | yes | M2 |
| [x] | `trees-conifer` | Subalpine fir, Engelmann spruce, Douglas fir, limber pine, white fir; juniper later | B1-B6 | yes | M1 |
| [x] | `trees-broadleaf` | Fremont and narrowleaf cottonwood, box elder, peachleaf willow, Gambel oak (aspen, bigtooth maple later) | B3-B5 | yes | M1 |
| [ ] | `flowers` | Wildflowers and forbs, petals to pollen | B3-B6 | yes | M0 |
| [ ] | `ground-litter` | Fallen leaves, needles, twigs, dead grass | B3-B5 | | M0 |
| [ ] | `moss-lichen` | Lichen on rock, moss, biological soil crust | B4-B6 | | M0 |

## Animals

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [ ] | `fauna-mammals` | Bison, pronghorn, mule deer, elk, wolves, beaver | B2-B5 | | M0 |
| [ ] | `fauna-birds` | Raptors, waterfowl, songbirds; flocks over the lake | B1-B5 | | M0 |
| [ ] | `fauna-insects` | Pollinators, grasshoppers, ants | B4-B6 | | M0 |
| [ ] | `fauna-aquatic` | Fish, brine shrimp | B3-B6 | | M0 |
| [ ] | `behavior` | Movement, herding, foraging, day cycles | B1-B5 | | M0 |

## Motion

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [ ] | `wind` | Wind field driving plants, dust, water, sound | B1-B5 | yes | M0 |
| [ ] | `plant-motion` | Biomechanics of swaying grass, branches, leaves | B2-B5 | yes | M0 |
| [ ] | `water-flow` | Flowing and rippling water: **merged into `water-rivers`** (its Decision 4, accepted by the lead 2026-12-12) | B2-B5 | | - |
| [ ] | `particles` | Dust, pollen, seeds, insects in sunbeams | B3-B6 | | M0 |
| [ ] | `physics` | Collisions and contact for when things touch | B3-B5 | | M0 |

## Sound

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [ ] | `audio-core` | Synthesis engine, mixing, spatialization | all | | M0 |
| [ ] | `sound-wind` | Wind in grass, trees, around rocks | B2-B5 | | M0 |
| [ ] | `sound-water` | Streams, lake shore | B2-B5 | | M0 |
| [ ] | `sound-wildlife` | Birdsong, insects, mammals, synthesized from models | B2-B5 | | M0 |
| [ ] | `sound-propagation` | Distance, terrain occlusion, reverb in canyons | B2-B5 | | M0 |

## Micro

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [ ] | `micro-plant` | Leaf surface, trichomes, stomata, cells, chloroplasts | B5-B6 | yes | M0 |
| [ ] | `micro-soil` | Mineral grains, pores, fungal threads | B5-B6 | | M0 |
| [ ] | `micro-water` | Droplets, surface tension, microorganisms | B5-B6 | | M0 |

## Experience

| | id | Layer | Bands | Dive | Level |
|---|---|---|---|---|---|
| [x] | `flight-camera` | Speed-adaptive flight from orbit to millimeters | all | yes | M2 |
| [ ] | `xr` | VR via OpenXR | all | | M0 |
| [ ] | `hardware-tiers` | Quality scaling for weaker and stronger hardware | all | | M0 |
| [ ] | `time-slider` | Live clock and seasonal controls in apps/stw (ADR 0039), layer spec pending | all | | M0 |

---

Adding a layer: add a row here in the right domain, pick an unused kebab-case id, create `layers/<id>/README.md` from the template. If the new layer changes another layer's contract, write an ADR in [docs/decisions/](docs/decisions/).
