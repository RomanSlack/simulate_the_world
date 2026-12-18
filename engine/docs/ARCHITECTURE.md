# Architecture

**Status:** Draft v0, Phase 0 (2026-12-10). Decisions marked *(ADR NNNN, Proposed)* are recommendations awaiting human acceptance in [decisions/](decisions/). Research behind each choice is in [research/](research/).

This document explains how the pieces fit together so that hundreds of agents can each improve one piece without breaking the whole. If something here conflicts with an accepted ADR, the ADR wins; fix this document.

---

## 1. The shape of the problem

| Quantity | Value | Consequence |
|---|---|---|
| Scale range | 10^7 m (whole Earth) to 10^-5 m (stomata) | 12 orders of magnitude, about 40 quadtree levels |
| Frame budget | 10.0 ms at 1920x1080 on an RTX 4070 SUPER | Every layer shares one 10 ms pie, including content generation |
| VRAM | 12 GB (10 GB working budget) | Resident detail must follow what the screen needs, never area |
| f32 precision at Earth radius | 0.5 m | f32 world positions are unusable; see section 5 |
| 1000 mph | 447 m/s, 4.5 m per frame | At low altitude the near field turns over several times a second |
| Data resolution floor | about 0.5 m (Utah lidar), 30 m globally | Everything finer is generated |

No shipped system spans this range. Pieces exist: planet-to-ground (Outerra, Microsoft Flight Simulator, Google Earth, Cesium), ground-to-hand (Ghost of Tsushima grass, Nanite foliage), molecule-to-cell (cellVIEW). **Our novel contribution is stitching them together under one consistency contract.** See [research/02-multiscale-rendering.md](research/02-multiscale-rendering.md).

## 2. The stack *(ADR 0001, Accepted 2026-12-10)*

| Concern | Choice | Why |
|---|---|---|
| Engine language | **Rust** (stable, pinned in `rust-toolchain.toml`) | Native performance; the strict compiler catches the class of mistakes agent swarms make most (memory, threading, type mismatches) before they reach a GPU hang |
| GPU API | **wgpu 31.x** on Vulkan (primary), with a `wgpu-hal` escape hatch to raw Vulkan for the rare pass that needs it | Bindless, 64-bit atomics, subgroups, timestamps, f16, multi-draw-indirect-count are stable. Ray tracing and mesh shaders are experimental but present. Same code reaches Windows, macOS, and a reduced web tier |
| Shaders | **Slang** -> SPIR-V -> naga (ADR 0001, accepted after spike S2) | Shader code outlives the GPU API. S2: Slang and WGSL paths bit-identical; naga costs about 18% only through a configurable loop-bounding check; raw SPIR-V passthrough reserved for features naga cannot read |
| Offline data pipeline | **Python** (GDAL, PDAL, PROJ, rasterio) | The geospatial ecosystem lives there. Output is engine tiles; the engine never links Python |
| Bench scoring | **Python** (PyTorch for learned metrics) driving the Rust headless renderer | Metric models (DINOv2, CLIP, LPIPS) are Python-native |
| Profiling | wgpu-profiler + Tracy, RenderDoc (Python API for agents) | Agent-readable traces on Linux |
| XR (later) | OpenXR | Standard; wgpu interop exists |

No custom GPU abstraction layer on top of wgpu for now: we have one backend, and building flexibility for an unmeasured future is speculative. If the flagship path later moves to raw Vulkan, the CPU-side render plumbing is rewritten (bounded cost); shaders and all world science survive because they never depended on wgpu.

Known gaps and mitigations: wgpu exposes a single queue (no async compute), so generation work is scheduled inside the frame graph with explicit budgets. Hardware ray tracing is experimental, so nothing in the M2 Dive depends on it; it is an upgrade path for shadows and GI. Details in [research/01-language-and-gpu-stack.md](research/01-language-and-gpu-stack.md).

## 3. Scale bands

Bands are keyed by **camera distance to the nearest surface**, not altitude. Adjacent bands overlap; in the overlap both representations exist and are cross-faded or geomorphed.

| Band | Camera distance | Representation | Source | Handoff |
|---|---|---|---|---|
| **B0 Orbital** | 10,000 km to 200 km | Cube-sphere quadtree terrain, analytic ocean, atmosphere LUTs, coarse cloud field | Global DEM, land cover | Split by screen-space error |
| **B1 Regional** | 200 km to 10 km | Finer quadtree levels; forests are a *material* (canopy BRDF with prefiltered shadowing); volumetric clouds | 30 m DEM, then lidar; vegetation maps | Vegetation material must match B2 statistics |
| **B2 Landscape** | 10 km to 1 km | GPU-driven terrain clusters; forests as a stand material (canopy BRF baked from the trees, plus a per-crown contrast term) *(ADR 0010 Amendment 1, Proposed)* | Lidar to its 0.5 m limit; procedural placement on data | At about 1 km trees become explicit one by one by integer hash; the material keeps the residual |
| **B3 Local** | 1 km to 100 m | Per-tree cluster meshes, rocks; **procedural refinement below data begins** | Procedural, conditioned on data | Grass appears as density field, then blades |
| **B4 Near** | 100 m to 1 m | GPU-generated grass blades, shrubs, terrain micro-relief, litter | Procedural, seeded by tile address | The approached blade is promoted to a hero generator |
| **B5 Macro** | 1 m to 1 mm | Hero plant geometry: venation, trichomes, soil grains; translucent leaf shading; macro-lens depth of field | Procedural, seeded by plant id + surface (u,v) | Surface shading hands off to explicit cell geometry |
| **B6 Micro** | 1 mm to 10 um | Epidermal cells, stomata, cuticle wax as SDF/mesh hybrid; ray-marched translucency; microscope optics | Procedural, seeded by leaf id + cell lattice coordinate | Terminal band (organelles later) |

B0 to B2 are proven territory. B3 to B4 are proven in games but not at planetary extent. **B5 to B6 are new ground**; that is where this project will publish things nobody has seen before.

## 4. The world is a refinement tree, not a scene

This is the central idea. There is no scene file and no list of objects. There is a tree of addresses, and generators that fill nodes on demand.

**Addressing.** Every piece of content has an integer key:
- terrain-attached content: `(face 0..5, level 0..32, i, j)` on the cube-sphere, with S2's face numbering, axes and (i, j) orientation but not S2 cell ids *([ADR 0006](decisions/0006-cell-keys.md), accepted)*,
- object-attached content: the parent key extended with `(object id, part, u, v)` (a tree, a leaf, a blade, a cell on that blade).

**Seeds.** Every random choice is `hash(key, layer_id, world_seed)`. **Never seed from float positions.** This is what makes it the same blade of grass on every visit, on every machine.

**Generators.** Each layer contributes pure functions:

```
generate(parent_payload, key, seed, inputs) -> payload
```

*Amended by [ADR 0006](decisions/0006-cell-keys.md) (accepted):* `parent_payload` is optional, and generators whose output is closed-form in (key, data) evaluate absolutely and must not read it; an `events` input (world-state event log, ADR 0007, Proposed) is added, empty by default.

Purity buys determinism, caching, parallel ownership, and testability. A generator may read its parent node, data tiles for its key, and other layers' published outputs for the same key. It may not read global mutable state or the clock.

**The consistency contract.** For every generator, *aggregating the children must reproduce the parent* within tolerance: height, coverage, mean albedo, normal distribution, transmittance. This is the mipmap property generalized to geometry and appearance. It is automatically testable (render node, render children and downsample, compare), and it is the main guard against the real risk, which is **appearance jumps between bands** more than geometric popping: a forest seen from 10 km must have the color and shadowing statistics of the trees you land among.

**Residency.** Generated payloads live in GPU pools keyed by address with LRU eviction (virtual-texturing style). Above data resolution, a miss loads tiles from disk. Below it, a miss queues a generator job with a per-frame GPU-millisecond budget. When the budget is spent, the parent keeps rendering: graceful degradation, never holes.

**Load scales with v / d** (camera speed over distance to surface). A camera whose speed is proportional to distance is constant cost. 1000 mph at 100 m altitude is the deliberate stress case on the bench.

## 5. Precision and coordinates

- World positions: **f64 ECEF** (Earth-centered, Earth-fixed, WGS84) on the CPU. About 1 nm resolution at Earth's surface, which is enough for 10 um cells.
- GPU: **camera-relative f32** only. Each node stores positions relative to a local anchor; the CPU sends anchor minus camera in f64, cast to f32.
- Depth: **reversed-Z** with a near plane that scales with distance to the surface.
- B5 and B6 use nested local frames attached to the hero object, so microscope-scale math is done in micrometers, not in Earth coordinates.
- The consumer RTX 4070 runs f64 at 1/64 speed: **no f64 on the GPU.**
- Heights in tiles are ellipsoidal; a global geoid layer (EGM2008) derives sea level. Utah lidar (NAD83/NAVD88) is transformed with time-dependent PROJ pipelines, never assumed equal to WGS84 (they differ by around a meter, which matters at 0.5 m resolution).

## 6. Frame anatomy *(frame order: [ADR 0011](decisions/0011-lighting-frame-order-and-light-inputs.md), Accepted 2026-12-11)*

One GPU-driven frame, sketched (each pass is owned by a layer and has a line in `bench/budgets.toml`). The order is not hand-written: it follows from each pass's declared reads and writes in render-core's frame graph.

```
CPU: camera update (f64), per-anchor offsets, read back last frame's missing-node list, issue generation jobs
     (tree traversal, LOD selection and culling run on the GPU: S1 measured 5 to 14+ ms for a naive CPU walk;
      S1b measured GPU selection at 0.17 to 0.21 ms p50 on the stress segment, 4 px and 2 px targets)
GPU:
  1. generation jobs      (budgeted: new nodes for terrain, vegetation, hero objects)
  2. GPU culling          (frustum + occlusion, per cluster)
  3. visibility buffer    (one cluster-based rasterizer for ALL triangle content, every band; resolve: vis.depth, vis.material_id)
  4. light inputs         (lighting.horizon, lighting.sun, lighting.sky, lighting.env: sun and sky visibility, prefiltered environment)
  5. opaque material resolve (each layer's materials, from the visibility buffer, reading the light inputs)
  6. lighting.reflect     (reflections from the shaded opaque frame)
  7. water and other reflecting transparent surfaces
  8. volumes              (atmosphere, clouds, B6 translucent cells: ray-marched)
  9. post                 (exposure, temporal upscaling, optics: DOF, microscope look)
```

Illustrative budget at the worst point of The Dive (to be measured, then owned per layer):

| Pass | Target ms |
|---|---|
| Generation | 1.5 |
| Culling + visibility buffer | 2.0 |
| Material resolve | 1.5 |
| Atmosphere + aerial perspective | 0.5 |
| Clouds | 1.5 |
| Lighting / GI / shadows | 2.0 |
| Post + upscaling | 0.7 |
| Headroom | 0.3 |

Vegetation's share of these lines (one envelope per band instead of a line per plant type) is proposed in [ADR 0017](decisions/0017-vegetation-frame-budget.md).

**Biggest unexamined risk (spike S1):** Nanite-style cluster rendering relies on building the cluster hierarchy *offline* from static meshes. Our geometry is generated at runtime while flying at up to 1000 mph. Building cluster hierarchies inside the frame budget has, as far as we know, not been demonstrated. If S1 fails, fallbacks include: generators that emit pre-clustered geometry directly (cluster-native generation), simpler per-node LOD meshes, or GPU-instanced templates generated once per species and varied by parameters.

Full path tracing does not fit 10 ms on this GPU. The plan: render below native resolution with temporal upscaling, probe or radiance-cascade GI, and hardware-RT shadows when wgpu's ray query matures.

## 6b. Where realism actually comes from

Priority order for effort, based on why rendered landscapes usually look fake:

1. **Content** (generators): correct distribution, variation, age, wear, clutter, and small-scale detail. This is the hard 80%. A perfect lighting model on a statistically wrong meadow still looks fake.
2. **Lighting**: global illumination, shadows, sky light, aerial perspective.
3. **Material model**: physically measured optical properties. Note that no single model covers rock, leaf translucency, water, fur, and cells; this seam will evolve, so it is versioned.

"One super shader" is not the goal: one giant branching shader (an ubershader) wastes GPU occupancy. The goal is one *physically consistent* pipeline of many specialized passes.

**Seam between world science and rendering.** Generators publish *parameters and fields* (blade length, curvature, dryness; rock type, moisture, lichen cover), not final triangles. Turning parameters into geometry belongs to the rendering side, so a renderer rewrite does not require rewriting the science. This costs an extra step per frame and leaks at band transitions (far-field appearance depends on near-field statistics through the consistency contract); we accept both.

**Truth reference.** Lighting accuracy is judged against an offline physically based render of the same small bench scene with identical geometry. Start by exporting bench scenes to **Mitsuba 3** (open-source research renderer) instead of building our own path tracer; build our own only if that proves limiting. Matching the reference fixes light transport only; content realism is judged against real photos and measurements.

**Borrowing from other engines.** Learn from published talks and papers (SIGGRAPH, GDC) and cite them. Never copy code under restrictive licenses (Unreal Engine source in particular). Open-licensed references: Mitsuba 3, pbrt-v4, Bevy, Filament.

## 7. Layers as plugins

Every row in [LAYERS.md](../LAYERS.md) is a layer. A layer is a self-contained directory, and a layer can be added without editing the engine core.

```
layers/<id>/
  README.md            spec, contract, budgets, metrics (from _TEMPLATE.md)
  Cargo.toml           the layer is one Rust crate: stw-<id>
  src/                 generators, contract types, pass registration
  shaders/             Slang modules (ADR 0001)
  tests/               unit + contract tests (including the consistency contract)
  experiments.jsonl    every attempt an agent made: hypothesis, scores, kept or reverted
```

A layer declares to the engine:

- **bands** it is active in,
- **dependencies**: which other layers' outputs it reads,
- **contract types**: what it publishes (e.g. `terrain` publishes height and normal queries by key; `atmosphere` publishes transmittance and in-scatter LUTs),
- **generators** per band (section 4),
- **GPU passes** registered into the frame graph, each with a budget line,
- **bench scenes** that isolate it.

The engine core (`core-coords`, `render-core`, `streaming`, `procgen-core`) is the orchestrator: refinement tree, residency, scheduling, frame graph. It knows nothing about grass or clouds. That separation is what makes "add a new piece of reality" a plugin, and what lets swarms work in parallel with path-based ownership.

**Static vs dynamic.** Prefer content that is a pure function of `(key, time)`: wind as procedural turbulence of position and time, grass sway as a function of wind and blade properties. This keeps determinism and streaming trivial. Genuinely stateful simulation (a herd moving across the valley, water flow) runs as a deterministic fixed-timestep sim, seeded and replayable, and publishes its state through a contract like any other layer.

### Simulation level of detail

Treat motion as part of scale consistency. For example, a tree silhouette may be represented by a bending centreline until branch movement spans pixels. At closer range rotate the stem sections with the local tangent, flex branches about their attachments and carry the bark with the wood. The roots stay fixed at every scale. Near a waterfall retain the incoming discharge and bed contacts while resolving recirculation, spray trajectories and transport of surface foam. Increasing texture resolution alone cannot fix the path of an object.

1. Choose the simplest model that reproduces the visible motion. For a small displacement normal to the view, estimate pixels as focal length in pixels times displacement in metres divided by depth in metres. Include zoom and output size. Check cumulative drift over the shot, since subpixel errors can accumulate.
2. Keep world state independent of the observer. Derive finer motion from the same parent state, time and stable keys. Blend residual motion over an overlap. For a stateful solver, preserve boundary flux, momentum and phase through refinement and restriction. Avoid double-counting during the overlap.
3. Record fixed-camera clips up close and far away, then cross the transition in both directions with the same seed and timeline. Check anchor drift, contact gaps, velocity jumps, lighting and reflections. Compare against a real sequence or measured constraint at each scale. Report screen error and GPU p99 at both ends and during the transition. Record any unresolved approximation and where it becomes visible.

## 8. Real Earth data *(ADR 0003, Proposed)*

The data pipeline turns measured Earth into engine tiles. It runs offline, never at runtime.

```
catalog (STAC entry per source: URL, version, checksum, license, attribution)
 -> ingest   (windowed reads, immutable raw store in $STW_DATA/raw)
 -> normalize (datums, vertical references, units, nodata)
 -> fuse     (multi-resolution elevation blend with bias correction)
 -> un-human (mask and reconstruct human landforms, re-route hydrology, set natural lake level)
 -> derive   (slope, aspect, flow, wetness, insolation, geology, soil, vegetation ids, climate)
 -> tile     (cube-sphere quadtree, per-layer pyramids)
 -> package  (content-addressed tiles + manifest + generated ATTRIBUTION)
```

Starter datasets (details, licenses, URLs in [research/03-earth-data-salt-lake-valley.md](research/03-earth-data-salt-lake-valley.md)):

| Need | Dataset |
|---|---|
| Global land elevation | Copernicus GLO-90 global (71.1 GB as distributed, re-encoded to fit the 60 GB terrain budget), GLO-30 per region on demand, lidar for showcase regions (see storage strategy below); GEDTM30 for bare earth (CC BY) |
| Oceans | GEBCO 2026 (public domain) |
| Salt Lake Valley terrain | UGRC 0.5 m lidar, USGS 3DEP 1 m |
| Great Salt Lake basin | USGS half-meter lakebed model (set any natural lake level) |
| Natural vegetation | LANDFIRE Biophysical Settings (pre-settlement), refined with SSURGO ecological sites |
| Soils, geology | SSURGO / SoilGrids, USGS geologic maps |
| Climate | PRISM 800 m (Utah), CHELSA (global, CC0) |

**Storage strategy (decided 2026-12-10 after spike S4):** global Copernicus GLO-30 measured at 589 GB on AWS (at least about 217 GB re-encoded), which does not fit the reference machine. So:
- **Global baseline: GLO-90** (about 1/9 the size) stored locally, refined procedurally below 90 m.
- **GLO-30 ingested per region on demand** from the cloud-optimized AWS copy (range reads), by the offline pipeline as a background job, never at frame time; cached on disk with an LRU budget. Regions on the golden camera paths are pre-ingested.
- **High-resolution lidar only for showcase regions**: the Salt Lake Valley costs about 1.4 GB at 1 m and about 5.5 GB at 0.5 m.
- Datum handling is mandatory and must be tested by known-offset injection, not by agreement with Copernicus: S4 found the naive (wrong) datum handling *agrees better* with Copernicus than the correct one. Always name the target frame explicitly (PROJ silently treats NAD83 as WGS84, a 1.35 m horizontal error).

**Baseline epoch: "Natural Present" (`NP-1991-2020`).** Today's geology and terrain with human landforms undone, 1991 to 2020 climate normals, Great Salt Lake at its natural level of roughly 4,200 to 4,207 ft, native plants and animals of roughly 1800 to 1840. *(ADR 0004, Proposed.)*

Two build profiles: `open` (public domain, CC0, CC BY only: the default) and `research` (may include non-commercial sources such as FABDEM and WorldClim). The community build must stay `open`.

Hard part to expect: **un-humaning.** Bare-earth lidar removes buildings but keeps the Bingham Canyon pit (about 4 km wide, 1.2 km deep), tailings, gravel pits, freeway cuts, and lake causeways. This is its own task track inside `data-pipeline`.

## 9. The bench: how we hill-climb *(ADR 0005, Proposed)*

Nothing merges on opinion. The bench is the referee. Full design in [research/04-hill-climbing-and-evaluation.md](research/04-hill-climbing-and-evaluation.md).

- **Headless renderer** (same engine, offscreen) plus a Python scoring package. Agents cannot edit the bench or its references (CODEOWNERS).
- **Golden camera paths:** `dive-orbit-to-grass`, `dive-grass-to-orbit` (must reproduce identical content), `valley-flyover`, `twin-peaks-walk`, `macro-blade`, plus isolated per-layer scenes.
- **Modes:** `quick` (about 1 minute, the agent's inner loop), `full` (before a PR), `gate` (merge queue, reference GPU, held-out data, judge panel), `nightly` (drift detection).
- **Scorecard:** one JSON line per run appended to `out/scorecards.jsonl` the moment the run finishes. Perf, physics tests, realism metrics with noise thresholds.
- **Gate order:** hygiene (build, tests, determinism hash) -> **perf (hard: p99 frame time 10.0 ms on every path, per-pass budgets, VRAM)** -> **physics tests (hard)** -> realism (target metric improves beyond noise, nothing else regresses beyond noise, held-out moves the same way as public) -> judge panel (can veto, cannot approve alone) -> human spot checks.

Starter metrics:

1. GPU p99 frame time and per-pass time.
2. Physics: sky radiance vs libRadtran, white-furnace energy test for materials, terrain vs lidar, determinism hash, consistency-contract loss per generator.
3. Per-class realism on photo-matched views: real photos with known location and time are re-rendered from the same viewpoint, and sky, rock, grass, tree, and water patches are compared using the engine's exact material-id buffer.
4. Global realism guards: FD-DINOv2, CMMD.
5. FLIP difference against an offline path-traced reference of the same frame (for lighting).

Anti-gaming: references and held-out views never enter the runtime or the repo; agents see held-out results only as pass or fail; the Pareto rule stops trading one metric for another; perf is never traded for quality; physics tests outrank perceptual scores. **Before agents climb a perceptual metric, run a small blind human study** to confirm it agrees with human judgment on landscape renders (no metric has been validated for that yet).

## 10. Repository layout

```
README.md  AGENTS.md  CLAUDE.md
engine/
  Cargo.toml  Cargo.lock  rust-toolchain.toml  LAYERS.md
  docs/
    ARCHITECTURE.md  ROADMAP.md  HARDWARE.md
    decisions/       ADRs
    research/        research notes
  layers/<id>/       one crate per layer (engine core layers included)
  apps/stw/          the binary: window, flight camera, wiring
  bench/             headless harness, paths, scenes, scoring, budgets (protected)
  pipeline/          Python data pipeline (catalog, ingest, un-human, tile)
  tasks/<id>/        task files (see AGENTS.md)
  gallery/           live captures and evaluation images
  journal/           daily notes
  spikes/            experiments
  tools/             development scripts
```

The `bench` and `data-pipeline` rows in LAYERS.md live in `bench/` and `pipeline/` rather than `layers/`, because they are tools rather than runtime layers.

## 11. Open questions (decisions needed)

| # | Question | Default if nobody decides |
|---|---|---|
| 1 | Camera speed model | **Resolved 2026-12-10:** speed proportional to distance from the surface, capped by speed/distance at 4.47 per second (the S1 stress case). Constant 1000 mph would take about 6 hours to descend from orbit. 1000 mph at 100 m is a dedicated bench path, `stress-1000mph-100m`. See layers/flight-camera/README.md |
| 2 | ECS for dynamic simulation: standalone `bevy_ecs`, or a small custom scheduler? | Decide in Phase 1 with a spike; static content does not need an ECS at all |
| 3 | Adopt S2 cell ids directly for addressing, or a custom cube-sphere key? | **Resolved 2026-12-10** by [ADR 0006](decisions/0006-cell-keys.md) (accepted): custom `(face, level 0..32, i, j)` key on S2 geometry. S2 ids stop at level 30 (8.6 mm); B4 needs level 31 |
| 4 | Web tier: when, and at what quality? | Not before Phase 3 |
| 5 | VR runtime: SteamVR on Linux (Monado), or Windows first? | Defer to the `xr` layer spec |
| 6 | Task coordination at community scale: stay with in-repo task files, or move to GitHub Issues? | In-repo files for agents; mirror to Issues when the community opens |
| 7 | License for the code | Needs the owner's decision before the community opens |
| 8 | Spectral or RGB light transport (real-time and reference) | Spectral reference, RGB real-time, until a spike measures the real-time cost of spectral |
