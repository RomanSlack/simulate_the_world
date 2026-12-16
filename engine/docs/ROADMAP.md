# Roadmap

The strategy in one line: **build a crude Dive all the way down first, then let swarms climb every layer in parallel.**

A beautiful terrain renderer with no path to a blade of grass teaches us little. A crude, complete, end-to-end Dive at 100 FPS exposes every hard handoff early (precision, streaming, band transitions, appearance consistency) and gives every layer a place to live and a scorecard to climb.

---

## Phase 0: Foundations on paper (now)

Goal: every agent that arrives knows the mission, the architecture, the rules, and has a task waiting.

- [x] Mission and principles ([README.md](../../README.md))
- [x] Swarm working rules ([AGENTS.md](../../AGENTS.md))
- [x] Layer checklist and maturity ladder ([LAYERS.md](../LAYERS.md))
- [x] Reference hardware profiled ([HARDWARE.md](HARDWARE.md))
- [x] Research: stack, multiscale rendering, Earth data, evaluation ([research/](research/))
- [x] Architecture draft ([ARCHITECTURE.md](ARCHITECTURE.md))
- [ ] ADRs 0001 to 0005 accepted by the owner (0001, 0004 accepted; 0002, 0003, 0005 still Proposed; 12 of 17 ADRs accepted)
- [ ] Open questions in ARCHITECTURE.md section 11 answered (or defaults accepted)
- [x] Every Phase 1 layer specced to **M1** (task files ready in `tasks/`)
- [ ] Code license chosen

**Exit:** ADRs accepted, Dive layers at M1.

## Phase 1: The skeleton

Goal: fly from orbit to the Salt Lake Valley floor over real terrain under a real sky, at 100 FPS, measured by the bench.

- Cargo workspace, pinned toolchain, CI (build, tests, llvmpipe image tests)
- `core-coords`: f64 ECEF, camera-relative rendering, reversed-Z
- `procgen-core`: address keys, seeded hashing, determinism hash
- `render-core`: wgpu device, frame graph, GPU timestamps per pass
- `planet-shape` + `terrain`: cube-sphere quadtree, global 90 m data, 30 m per region on demand, Salt Lake Valley lidar subset, screen-space-error LOD
- `atmosphere` + `celestial`: physically based sky, sun at a given date and time
- `flight-camera`: speed-adaptive flight
- `pipeline`: catalog, ingest, tile for global coarse plus one Salt Lake Valley lidar area
- `bench`: headless runner, `dive-orbit-to-grass` path (ending at ground level for now), perf scorecard, JSONL output

**Exit:** `bench full` reports p99 at or under 10.0 ms on the orbit-to-valley path, with a determinism hash, on the reference machine.

**Status 2026-12-11:** the skeleton exists and is flyable: `apps/stw` (window or headless) flies `dive-orbit-to-valley-wgs84` from 10,000 km to the ground over real terrain (GLO-30, 1 m lidar), measured land albedo (MODIS), the atmosphere (black space, limb, aerial perspective), sun, Moon disc and stars, and mountain shadows, at frame p50 1.4 ms / p99 2.4 ms on the RTX 4070 SUPER (desktop in use, not yet the exclusive gate run). Clouds (`--clouds`) and ground detail (`--micro`) are wired but over budget. Missing for the exit: `bench full` on this app with the determinism hash and the exclusive reference run. See [STATUS.md](STATUS.md).

## Phase 2: The Dive v0 (crude, complete, all the way down)

Goal: every layer marked **Dive** in LAYERS.md reaches **M2**. Ugly is fine. Missing is not.

- Procedural refinement below data resolution (`terrain-micro`, `soil`)
- `ecology` placing plant communities from vegetation data
- Placeholder `grass`, `shrubs`, `trees-conifer`, `flowers`
- `clouds`, `water-lakes`, `ocean`, `lighting-gi`, `materials`, `camera-optics`
- `wind` + `plant-motion`
- Hero promotion and `micro-plant`: the first zoom into a blade to cell level
- Consistency-contract tests for every generator

**Exit:** the full `dive-orbit-to-grass` path runs from orbit to micro scale at 10.0 ms p99, and `dive-grass-to-orbit` reproduces identical content (same determinism hash per node).

### Showcase milestone: Two Trees

Two trees grown by a real growth simulation (not recipe-generated), saved at two bookmarked addresses in different places on Earth (first pair: one on Twin Peaks, one elsewhere in the Wasatch or across the planet). Fly from one to the other and back at 100 FPS. The bench rebuilds both from the event log on a clean cache and checks they are identical. Then do it for any other pair.

Exercises: real terrain data, `ecology` placement, `trees-conifer` growth simulation, `world-state` (ADR 0007), bookmarks, and long-distance fly-to in `flight-camera`.

## Phase 3: Measure everything

Goal: Dive layers reach **M3**. The scoreboard becomes trustworthy enough to climb.

- Reference photo sets for the Salt Lake Valley with location, time, and heading (evaluation only)
- Photo-matched views and per-class realism metrics
- Physics test suite per layer (sky radiance, white furnace, terrain vs lidar, ...)
- **Blind human study** to confirm the perceptual metrics agree with people on landscape renders
- Merge queue running `bench gate`, held-out set, judge panel

**Exit:** a regression in any Dive layer is caught automatically before merge.

## Phase 4: The climb (swarms go wide)

Goal: Dive layers toward **M4** (convincing in blind tests). This is where agent swarms run in parallel at scale, and where the community opens.

- Per-layer scoreboards published
- The Simulate the World site launches with The Dive video and the live scoreboards
- Contribution guide for outside humans and their agents

## Phase 5: Expand reality

Each of these is a new direction that should plug in without rewriting the engine:

- Animals, behavior, and sound layers
- VR (`xr`)
- Hardware tiers, from laptops to multi-GPU
- More regions, then the whole planet at Dive quality
- The time slider: seasons, then deep time (Lake Bonneville at its peak 18,000 years ago)
- Weather and long-running simulation (erosion, ecology over years)

---

Phases overlap. Phase 3 measurement work can start as soon as Phase 1 renders its first frame; spec work for Phase 5 layers can happen any time.
