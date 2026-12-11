# Layer: Terrain micro-relief (`terrain-micro`)

**Maturity:** M1 (Specced), with a first in-engine pass (terrain-micro-0002); M2 needs the gates below met and the app integration done
**Bands:** B3-B5 (detail appears at about 1 km for the 1 m blocks and reaches 0.1 mm sand grains at 1 cm)
**Depends on:** `terrain` (the surface drawn this frame: `vis.depth`; later a per-pixel normal), `render-core` (frame graph, `vis.depth`), `planet-shape` (geodetic frame of a region), `core-coords` (camera); later `soil` (ground recipe per map cell) and `geology` (lithology)
**Depended on by:** material resolve (today the app's `app.surface_resolve`), `lighting-gi` (sun visibility below `light.resolved_scale`), later `ecology` (where plants can root) and `ground-litter`

## Purpose

`terrain-micro` is **the ground below data resolution as discrete objects**: talus blocks, cobbles, gravel, soil crumbs and sand grains, generated from a measured particle-size distribution and drawn on top of the terrain the engine renders, so the ground gains detail continuously as the camera descends. It outputs per pixel a displaced surface (normal and depth offset), an albedo ratio and the grains' own sun visibility.

It is **not** responsible for: the continuous height field (`terrain`, which stays the reference surface the grains sit on), soil and rock colours as data (`soil`, `geology`; this layer carries one hard-coded recipe until they exist), BRDFs and the radiance composite (material resolve), fallen leaves and twigs (`ground-litter`), lighting at scales above the grains (`lighting-gi`).

## What reality looks like

The Dive ends on the Twin Peaks summit talus (40.594 N, 111.721 W, 3,425 m). The recipe there is S10's Broads Fork site ([spikes/s10-ground-surface](../../spikes/s10-ground-surface/README.md), `sites.json`, every number with its source):

- **Blocks:** talus b-axis sizes follow a Weibull distribution, d50 0.20 m, shape k 1.3 (Verdian et al. 2021, ESurf 9:1073, talus range 10 to 575 mm); 95% fragment cover (SSURGO map unit 508207, Rock outcrop 90%). Drawn as 8 octaves from 1 m to 7.8 mm, cover per octave 0.09 to 0.48 (Boolean model, occupancy n = -ln(1 - f) / A).
- **Shape:** platy shale and siltstone (Macrostrat, Big Cottonwood Fm): height 0.3 of the b-axis, angular convex blocks (Sneed and Folk 1958 form classes), 0 to 35% buried.
- **Colour:** four lithologies from their Munsell notation (10R 4/2 siltstone 30%, 5Y 5/2 shale 20%, 5B 5/1 siltstone 20%, 10YR 7/2 quartzite 30%), weathered to saturation x0.5 and value x0.8 (S10 climb step s02), crustose lichen on 18% of rock faces (UNVERIFIED estimate, 10 to 30% in the literature range S10 cites).
- **Fine earth:** Starley A horizon 10YR 5/3 (OSD), Post et al. 2000 albedo 0.23; soil crumbs 1.5 and 3 mm (OSD strong fine granular structure), sand octaves 1.5 to 0.1 mm from the SoilGrids 0 to 5 cm sand fraction (subclass split UNVERIFIED).
- **Area-mean albedo** of the drawn talus (all octaves resolved, sampled): see Metrics; it is what the far field must show.

## Representation per scale band

| Band | Representation | Source | Handoff to next band |
|---|---|---|---|
| B2 (10 to 1 km) | Nothing geometric (the 1 m blocks are under 1 px). The ground's area-mean albedo is what material resolve should use (published as `far_albedo`) | Recipe statistics | The 1 m octave appears at 1 px (about 1 km at 1080p, 60 deg) |
| B3 (1 km to 100 m) | Block octaves 1 m to 0.25 m as height-field displacement on the terrain, each fading in by footprint (1 to 4 px) | Recipe, integer-hashed grains | Continuous: finer octaves keep fading in |
| B4 (100 to 1 m) | All block octaves to 7.8 mm, crumbs; per-pixel ray march through each octave's shell; sun visibility through the grains | Same | Continuous |
| B5 (1 m to 1 mm) | Sand grains to 0.1 mm, crumbs | Same | Below 0.1 mm nothing yet (grain surface texture is the next octave, S10 limit) |

The handoffs are not switches: every octave's height weight `w_o = smoothstep(1 px, 4 px, d_o / foot)` is a continuous function of the pixel footprint, and so are the mean height and mean albedo the pass normalizes with (Scale consistency below).

## How the pass works (normative)

1. **Inputs per pixel:** terrain's depth (`vis.depth`). The terrain point P0 is rebuilt camera-relative from depth. The base plane through P0 takes its slope from depth finite differences at plus and minus r px, with r covering about 0.5 m of ground (2 to 64 px). That slope is a continuous function of the pixel (fixed-offset differences of a C0 surface), so neighbouring pixels' rays never jump between base planes. A per-pixel tangent plane from the faceted mesh would: terrain's own refinement noise makes neighbouring 4 px triangles differ by about 0.2 rad, which would shift a ray's hit on a 1 m block by up to 20 cm.
2. **Ground function:** `H = T + max(0, max_o w_o h_o) - m(foot)`, heights along the region's vertical. `h_o` is S10's grain octave (4 quadrant cells x up to 4 slots, integer-hashed occupancy, size, rotation, shape, burial, lithology).
3. **Camera-relative lattice (S17's precision finding):** each region (0.25 deg cells of latitude and longitude, planet-fixed anchor on the ellipsoid) has a tangent plane and a seed. The CPU places the camera on each octave's lattice in f64 (integer cell plus f32 offset in the cell); the GPU only adds the pixel's camera-relative offset, which is under about 1,000 grain sizes for every octave that is drawn. No absolute height or position ever enters f32.
4. **March:** because H is a max, a ray's first hit with H is the earliest of its hits with each octave alone. Octaves are marched coarse to fine, each only through its own shell `[-m, w_o hmax_o - m]`, and an octave is skipped when the ray has already hit something before entering its shell. Lateral step `min(0.25 d_o, 8 sqrt(d_o foot(t)))` (a fixed 0.25 d_o drew sawtooth silhouettes on blocks within a metre of the camera), at most 16 steps per octave (they widen to reach the shell's end), then bisection down to 2 px (1 to 8 halvings).
5. **Shading inputs:** normal from 2-footprint central differences of the top grain's weighted height (S10b p14) on the base slope; albedo `mix(matrix, grain albedo, w_top)`, so a grain's colour grows in with its height; albedo ratio = albedo / mean albedo at this footprint; sun visibility: the same per-octave shell march toward the sun, for octaves above 2 px (weight smoothstep(2 px, 8 px)).
6. **Determinism:** grain identity (which grain, octave, slot, lithology) comes only from integer hashes of (region seed, octave, cell, slot); positions and heights are continuous f32 values (CPU twin in f64, parity below).

## Scale consistency (AGENTS.md rule 4)

The tables in `src/tables.rs` are measured from the same grain function the GPU evaluates (CPU twin `src/ground.rs`), on 4,096 shared sample points (common random numbers, so the tables are smooth in footprint), at 73 footprints from 15 um to 4 m per pixel:

- `m(foot)`: mean of `max(0, max_o w_o h_o)`; subtracting it makes the drawn ground zero-mean on terrain's surface at every footprint, so the view from 1 km (no detail) and the view from 1 m (every octave) have the same mean ground height.
- `1 / mean albedo(foot)`: the published albedo is a ratio with mean 1 at every footprint, so the far field shows the base albedo and each octave's colours grow in around that mean instead of replacing it.

Not yet normalized: the change of mean shading as normals and grain shadows resolve (S10's K factors). It is measured below as the rendered block bias, detail on against detail off.

## Inputs

- `vis.depth` (render-core, Depth32Float reversed Z with TEXTURE_BINDING): terrain's surface this frame.
- Per frame (CPU): the camera (`core-coords` `CameraState`), the direction to the Sun (ECEF), options (`FrameOpts`).
- Recipe: `GroundRecipe::talus_broads_fork()` for the whole planet (Open question 2).

## Outputs (contract)

GPU, registered with the frame graph by `TerrainMicro::new` (pass `terrain_micro.detail`, one compute dispatch, reads `vis.depth`):

```text
terrain_micro.surface   Rgba16Float  xyz: shading normal, ECEF axes, unit
                                     w:   displacement along the view ray (m; < 0: nearer than terrain)
                                     sky pixels: (0, 0, 0, 0)
terrain_micro.material  Rgba16Float  rgb: albedo ratio (mean 1 at every footprint): albedo = base albedo x ratio
                                     a:   sun visibility through the grains in [0, 1];
                                          < 0 where no detail is drawn (keep terrain's own normal and shading)
```

CPU (`stw-terrain-micro`): `TerrainMicro::{new, set_frame}`, `FrameOpts`, `Region::of(ecef)`, `tables.far_albedo` (the recipe's area-mean albedo), `ground::point_sample` (the CPU twin: height, top grain and albedo at a point, for placement by other layers).

Guarantees:
1. Mean height of the drawn ground over any footprint's area equals terrain's surface within 1% of the largest grain drawn at that footprint; the albedo ratio's mean is 1 within 2% (test `tables_hold_on_fresh_samples`; measured values in Metrics).
2. CPU twin and GPU agree within the S2 tolerance (0.37 mm) on heights, and on grain identity away from height ties (test `gpu_matches_cpu_twin`).
3. Every output is a pure function of (camera, Sun, recipe, region seed, terrain depth): no history.

## Budgets

- **GPU time:** target 1.5 ms p99 at 1080p below 10 m (the S10b target the task carries). ADR 0017 does not name a ground-detail line: its frame plan gives "terrain, soil and rock materials" 0.3 ms of material resolve and "rocks and other geometry" 0.1 ms of visibility below 1 km, which is far under what any measured ground renderer costs. The 1.5 ms needs an ADR 0017 amendment (Open question 1); measured cost in Metrics.
- **VRAM:** two Rgba16Float screen targets (16.6 MB at 1080p) plus under 8 KB of tables.
- **Disk:** none.

## Metrics

All on the NVIDIA L40S pod (Vulkan), 2026-12-11, `terrain-micro-harness` (standalone pass harness: terrain gpu-driven graph, then this pass and a sun-plus-sky resolve; not the live engine). Path `dive-orbit-to-summit` (5,301 frames, D is the camera's distance to the surface). Timing clocks sampled every 100 ms: 2,325 to 2,520 MHz while busy.

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `pass.terrain_micro` p99 below 10 m (1920x1080) | frames 3400-5300, 1 frame each | 1.5 ms | **4.72 ms** (fails; by D: 3-10 m 2.70, 1-3 m 2.57, 0.3-1 m 2.93, 0.1-0.3 m 3.63, under 0.1 m 4.79; 10-100 m 2.65) |
| `dive/pop_max_resolved` (ADR 0010 Am.1: share of pixels with resolved luma change over 2 levels, K=8, current vs previous frame's LOD camera) | frames 3400-5300 every 20 (95 frames), 1920x1080 | 1e-4 | **p99 1.28e-2, max 1.56e-2** (fails; median by D: 10-56 m 6.5e-3, 3-10 m 1.1e-3, 1-3 m 6.1e-4, 0.3-1 m 2.4e-4, under 0.3 m 1.1e-4 with 10 of 27 frames passing). For scale: a 1 s cross-fade between the detail-off and detail-on renders of the same frames (what S17 did at 2.8 m) scores 4.2 to 6.7e-2 per frame, a hard swap 0.88 to 0.96 |
| CPU vs GPU height (S2 tolerance) | 20,000 probe points 1 mm to 10 m from the camera, camera 3.1 km from the region anchor | 0.37 mm | 8.7 um max, 0.11 um mean; 0 grain identity mismatches |
| Mean height of drawn ground vs terrain (tables on fresh samples) | 4,096 fresh points, 19 footprints 15 um to 4 m | 1% of the largest grain drawn | 0.61 mm worst (0.06% of the 1 m blocks) |
| Albedo ratio mean (tables on fresh samples) | same | 1 within 2% | within 1.13% (worst: blue at 0.25 m footprint) |
| Rendered 16x16 block mean bias, detail on vs off (S7 method, 8-bit display luma) | frames 3400 (D 56 m) to 5100 (5 cm), 1920x1080, ~8,000 blocks per frame | abs mean bias under 2 levels where blocks hold many grains (D over 10 m) | 56 m: -1.23 mean (mean abs 2.64); 12 m: -2.70 (10.3); 3.7 m: -1.63; 1.1 m: -5.30; 0.38 m: +5.89; 0.14 m: +16.1; 5 cm: -8.6. Grain shadows account for 0.6 of the 1.2 levels at 56 m; the rest is normals (mean shading not normalized, Open question 6). Below a metre one 16 px block holds part of one grain, so the bias there measures content, not consistency |
| Albedo of the far field (recipe mean, sampled) | tables, all octaves resolved | published | sRGB-linear (0.203, 0.183, 0.165); the matrix alone (0.216, 0.138, 0.073) |

## Reference material for evaluation

S10's licenced talus, oak litter and gravel fan photos (`bench/references/ground-manifest.json`, held out from the engine) and its `ground/realism_score`; not yet run on this pass (it needs the score views rendered through the engine).

## Open questions

1. **Budget.** ADR 0017's frame plan has no ground-detail line (0.3 ms material, 0.1 ms geometry for all rocks). Measured cost in Metrics; an amendment is needed whatever the final number is.
2. **Recipe per place (contract request to `soil` and `geology`).** One talus recipe is drawn everywhere today; the valley, the oak foothills and the fans need their own (S10 has two more). Proposed: `soil` publishes a recipe id per map cell, `terrain-micro` blends recipes by integer hash at cell borders.
3. **ADR 0009 (planet-fixed 3D surface fields).** The grain lattice is 2D in the tangent plane of a 0.25 deg region. Inside a region it is planet-fixed and seam-free; at region borders (about 28 x 21 km here) grains are cut along a line, and a camera that crosses a border near the ground sees every grain change (the region follows the camera). The ADR-conforming fix is a 3D lattice with grains assigned to the slab around the ellipsoid (8 to 12 candidate cells per evaluation instead of 4, cost to measure). Not needed for The Dive (one region), needed before free flight near the ground.
4. **Contract requests to `terrain`:** (a) a per-pixel smooth normal (and the app README's request 2: linear shading inputs); today the base slope is rebuilt from depth; (b) the boundary of open question 4 in terrain's README: terrain's procedural octaves continue down to 2 mm cells under the talus, so the ground is both fBm-rough and blocky. Proposal: below the coarsest grain octave of the local recipe (1 m on talus) terrain's refinement amplitude goes to 0 where the recipe has grains, and terrain-micro owns that roughness.
5. **Steep ground.** Heights are along the vertical; detail fades out between 64 and 75 deg of slope (base normal z 0.45 to 0.25). Cliffs need another representation (terrain open question 5).
6. **Mean shading.** Normals and grain shadows change the mean radiance as octaves resolve (S10 measured this as its K factors); not normalized yet.

## Integration note for `apps/stw` (owner: the app agent; this task did not touch apps/stw)

1. After `app.terrain_bridge` (which copies `terrain.depth` into `vis.depth`), create `TerrainMicro::new(&gpu, &mut graph, w, h, GroundRecipe::talus_broads_fork(), None)` in place of the app's `terrain_micro.raster` slot (budget 0.1 ms there today; see Budgets). `vis.depth` needs TEXTURE_BINDING (it has it in the app's import).
2. Each frame: `micro.set_frame(&gpu, &camera_state, sun_dir_ecef, &FrameOpts::default())` before `run_frame`. Put the pass in timing group `terrain_micro` with `graph.set_timing_group`.
3. In the surface resolve, for pixels where `terrain_micro.material.a >= 0`: albedo = terrain base albedo x `material.rgb` (use `tables.far_albedo` as the base on talus until `soil` publishes one); shading normal = `surface.xyz` (ECEF); multiply the direct sun term by `material.a` (sun visibility through the grains). Where `a < 0`, keep the terrain's own shading. Depth: `surface.w` is the displacement along the view ray (m) for anything that needs the displaced depth (fog, DOF).
4. Remove the S17-style cross-fade to the standalone S10 renderer: this pass replaces it.
5. Expect 2.5 to 4.8 ms of L40S time below 10 m today (Metrics). That is over the 1.5 ms target; the app can keep it behind a toggle until terrain-micro-0003 lands.

## Log

- 2026-12-11: terrain-micro-0002 (claude-agent-micro1): crate `stw-terrain-micro`, pass `terrain_micro.detail` (S10's talus grains on the real terrain, octave fade 1 to 4 px, camera-relative lattice, zero-mean tables), standalone pass harness `terrain-micro-harness` (modes info, stills, consistency, pop, timing, parity, cpu-check). Numbers in Metrics, every attempt in `experiments.jsonl`. Findings: (1) Slang `continue` and `break` hang the kernel after naga again (journal 2026-12-10); the shader uses guards and loop flags only. (2) A fixed 0.25 d march step draws sawtooth silhouettes on blocks within a metre; a step of 8 sqrt(d foot) fixes most of it, and bisecting to 2 px instead of a fixed 6 halvings paid for it at 1 to 10 m (p99 4.11 to 2.70 ms at 3-10 m) but not under 0.3 m (2.7 to 4.8 ms). (3) The pop gate fails by about 100x at 10 to 56 m. The changed pixels are single-sample flips in the 1 to 4 px grains (a growing grain's edge crosses one of the 8 jitter samples: one flip is about 1/8 of the grain contrast, 10 to 40 levels), spread over the whole fine-gravel area, not a swap anywhere. Finer marching halved it (8.5e-3 at frame 3520 with 1/8 the step), grain shadows and a wider 2 to 8 px fade did not change it. The gate as written cannot pass any continuous morph of high-contrast sub-pixel geometry at K=8; the fix is to stop drawing sub-pixel grains as geometry (prefiltered appearance below about 4 px, S10's K factors) or an ADR 0010 amendment for continuous morphs (terrain-micro-0003).

