# Layer: Terrain (`terrain`)

**Maturity:** M1 (Specced)
**Bands:** B0-B4
**Depends on:** `planet-shape` (key to position mapping, bounds), `core-coords` (anchors, camera cell, precision guarantee), `procgen-core` (keys, seeds, noise), `data-pipeline` (height pyramid), `render-core` (culling, visibility buffer, frame graph), `streaming` (pools, residency)
**Depended on by:** `terrain-micro`, `soil`, `ecology`, `grass`, `shrubs`, `trees-conifer`, `flowers`, `water-lakes`, `water-rivers`, `ocean` (bathymetry), `atmosphere` (aerial perspective needs surface depth), `lighting-gi` (shadows), `flight-camera` (ground clearance, `d_nearest`), `bench`

## Purpose

`terrain` is the **solid surface of the Earth as one continuous height field**: ellipsoidal height in metres as a function of position, from the whole planet (B0) down to cells of about 2 mm at 1 m from the camera (B4). Above data resolution the heights come from measured, un-humaned elevation data; below it, from procedural refinement that is conditioned on the data and never contradicts it. It includes lakebeds and the seafloor. It generates the render clusters for that surface and answers height queries for every other layer.

It is **not** responsible for: discrete rocks, boulders, pebbles and talus as objects (`terrain-micro`); soil appearance and grains (`soil`); rock type and colour (`geology`); BRDFs (`materials`); water surfaces (`ocean`, `water-lakes`); removing human landforms from the data (`data-pipeline`); the ellipsoid and geoid (`planet-shape`).

## What reality looks like

- **Global range.** From about -10.9 km (Challenger Deep) to +8,849 m (Everest, 2020 survey) relative to sea level (standard values, UNVERIFIED in our notes). Seen from 10^7 m that whole range is at most 0.83 px tall (computed), so at B0 terrain is shading, not silhouette.
- **The Dive region** ([research 03 §2](../../docs/research/03-earth-data-salt-lake-valley.md)). Great Salt Lake natural level 1,280 to 1,282 m. Jordan River 4,220 to 4,500 ft (1,286 to 1,372 m). Provo shoreline 1,445 to 1,475 m and Bonneville shoreline about 1,585 m (5,200 ft): wave-cut benches, deltas and gravel spits that must survive as terraces. Broads Fork Twin Peaks 3,453 m (landing site); American Fork Twin Peaks 11,489 ft. That is about 2.1 km of relief from valley floor to summit; the range front rises most of that within a few kilometres (estimate from these elevations; to be measured on lidar). Wasatch Fault scarps, glacial U-shaped Little Cottonwood Canyon versus fluvial Big Cottonwood, moraines at the canyon mouths, talus of quartz monzonite and quartzite above treeline (same source).
- **Human landforms that must not appear** (removed by `data-pipeline`, verified here): the Bingham Canyon pit, about 4 km wide and 1.2 km deep; tailings, gravel pits, freeway cuts, causeways (research 03 §4).
- **What the data can resolve** ([research 03 §1](../../docs/research/03-earth-data-salt-lake-valley.md)). UGRC lidar: 0.5 m bare-earth DTM from QL1 (8 points/m^2), vertical RMSE 9.25 cm (2013-2014 Wasatch Front) and 10.0 cm (2023 Salt Lake County). USGS 3DEP: 1 m where lidar exists, 10 m nationwide. Globally 30 m: Copernicus GLO-30 is a surface model including canopy and buildings (EGM2008 heights); GEDTM30 is bare earth (CC BY 4.0). Oceans: GEBCO 2026 at 15 arc-seconds.
- **Data level on the cube.** A level-24 cell is 0.51 m x 0.53 m at Twin Peaks (computed), matching the 0.5 m lidar. Level 18 (35 m mean) and level 19 (17.6 m mean) bracket the global 30 m data.
- **Where procedural refinement takes over** (4 px target, computed with S1's split rule at 1920x1080 and 60 degrees). Inside the lidar area the data runs out at about **120 m** camera distance (level 24), the B3/B4 boundary. Outside it, the 30 m data runs out at about **4 to 8 km** (levels 19 to 18), inside B2. ARCHITECTURE §3 says procedural refinement "begins" in B3; that is only true inside the lidar area.
- **Roughness (measured, `terrain-0007`, [research 05](../../docs/research/05-wasatch-roughness-spectrum.md)).** On natural 0.5 m lidar, steep and alpine terrain follow one power law from 1 m to 256 m (2D PSD slope beta 3.9 to 4.2, H about 1): RMS height per octave doubles per octave (steep: 0.047 m at 1-2 m, 0.43 m at 8-16 m, 3.7 m at 64-128 m) and the median slope (35 to 36 deg) is the same at 0.5 m and 32 m, while the 90th percentile gains 6 to 7 deg from 32 m to 1 m. Fans, foothills and valley floor flatten below 4 m (fan beta 3.09 at 1-4 m vs 4.04 at 4-32 m; valley floor at the lidar noise level). Below 0.5 m there is no data: extend beta = 4 for steep rock for about a decade, and judge gentle ground against photos.
- **Heightfield limits.** A height field cannot represent overhangs or truly vertical faces. Little Cottonwood's granite cliffs are near-vertical; a height field stretches triangles there. Overhangs are out of scope for this layer (see Open questions).

## Representation per scale band

Levels are `CellKey` cell levels (`procgen-core` Addressing); a render cluster is keyed by its footprint cell at level L and holds the 8 x 8 cells at level L + 3 (S1's layout: 9 x 9 vertices, 128 triangles). Level ranges are for the 4 px target.

| Band | Cell levels | Representation | Source | Handoff to next band |
|---|---|---|---|---|
| B0 (10,000 to 200 km) | about 8 to 13 | Cube-sphere quadtree clusters on the ellipsoid; relief is sub-pixel, so normals carry the look | GEBCO 2026 seafloor, global DEM pyramid (pipeline) | Same quadtree; clusters split by screen-space error; CDLOD-style morph across the split |
| B1 (200 to 10 km) | about 13 to 18 | Same; curvature dominates the horizon | Global 30 m data (GEDTM30 bare earth, or GLO-30 where acceptable); 3DEP 10 m in the US | Same mechanism |
| B2 (10 to 1 km) | about 18 to 21 | Same clusters, GPU-driven selection and culling, drawn through the shared visibility buffer | Lidar 1 m and 0.5 m in the area of interest; **outside it, procedural refinement already starts here** (data ends at about 4 to 8 km) | Same mechanism |
| B3 (1 km to 100 m) | about 21 to 24 | Same | Lidar 0.5 m reaches its limit at about 120 m | Below level 24: procedural refinement, zero-mean detail on top of the data surface |
| B4 (100 to 1 m) | about 24 to 31 (max 32, the finest unit) | Same clusters down to 2 mm cells; detail octaves fade in with the morph factor | Procedural, conditioned on data (slope, roughness class; later geology and soil) | **B4 to B5:** terrain stops refining at level 32. Below that, ground detail belongs to `soil` and `terrain-micro` (grains, pebbles as objects or displacement). `terrain`'s surface remains the reference height they sit on. |

## How heights are produced (normative)

1. **Absolute evaluation.** A cluster's heights are a closed-form function of its key: data sampled from the height pyramid at the finest data level available for that key, plus procedural octaves selected by the key's level. No parent payload is read, so any node can be generated without its ancestors (S1's approach; see Open questions on ADR 0002).
2. **Data part.** The pyramid comes from `data-pipeline`, cell-aligned with `CellKey`, ellipsoidal heights, u16 quantized with a per-page offset and scale ([research 03 §5](../../docs/research/03-earth-data-salt-lake-valley.md)). Coarser pyramid levels must be **area-weighted means** of finer ones (cell areas differ by up to 2.087x across a face, `planet-shape`), so the data levels satisfy the consistency contract by construction. Between samples: a C1 interpolant (bicubic B-spline or similar), evaluated on samples minus a node reference height.
3. **Procedural part.** Detail octaves from `procgen-core` with wavelengths at or below the data spacing, **zero-mean in expectation**, amplitude table from the measured lidar spectrum (`terrain-0007`), modulated by data-derived fields (slope, roughness class). S1's ridged octaves are not zero-mean (+289 m mean shift at level 1, measured in `procgen-core`); that construction must not be reused.
4. **Relative heights.** All GPU height math is done as `h - h_ref(node)`: data samples are differenced against the node's reference before interpolation, and octaves are small by construction. At Twin Peaks an absolute f32 height has 0.24 mm spacing, which on a 2 mm cell is about +-6.5 degrees of normal noise (computed in `core-coords`).
5. **Displacement direction** is the geodetic normal (`planet-shape` mapping). Vertex positions come from `planet-shape`'s `rel_offset`, never from absolute f32 ECEF.
6. **Normals** from analytic derivatives of the interpolant and the octaves, not finite differences of stored heights.
7. **Cracks and popping.** Neighbouring clusters may differ by one level (2:1 balance enforced by selection). Vertices morph toward the coarser level's surface over the outer part of each cluster, as in CDLOD ([research 02 §1](../../docs/research/02-multiscale-rendering.md)), so shared edges match exactly; the last octave's weight follows the same morph factor. Skirts are the fallback if morphing alone leaves gaps at face edges. S1 had neither, and a hard octave cutoff.
8. **Selection** by screen-space geometric error (not just cell size in pixels as in S1), GPU-driven, using the camera cell from `core-coords`. Clusters whose generation misses the frame's budget are drawn from the nearest resident ancestor (never holes).

## Inputs

- `data-pipeline`: height pyramid pages (u16, offset, scale, ellipsoidal metres, cell-aligned, area-weighted means), plus derived roughness class and slope at data levels. Un-humaned; human-feature mask version recorded in the build manifest.
- `planet-shape`: `rel_offset`, `key_point`, `bounds`, `horizon_visible`, `cell_metrics`.
- `core-coords`: `CameraGpu` (camera cell), `Anchor`, `precision::check`.
- `procgen-core`: `CellKey`, `seed4`, `fbm`, canonicalization at face edges.
- `streaming`: cluster pool slots and data page residency; `render-core`: culling, visibility buffer, frame graph registration.
- Later, optional: `terrain-micro` zero-mean displacement field and `geology`/`soil` roughness parameters (contract change via ADR when they exist).

## Outputs (contract)

GPU (shader module plus buffers registered with `render-core`):

```text
struct TerrainCluster {        // one per resident cluster, in a pool buffer
  key: vec3<u32>,              // packed CellKey of the footprint (level <= 29)
  slot: u32,                   // vertex pool slot
  anchor: AnchorGpu,           // planet-shape anchor (c0, n0, I0, J0, h_ref)
  h_min: f32, h_max: f32,      // relative to h_ref, for culling and bounds
  morph: vec2<f32>,            // CDLOD morph range
}
fn terrain_vertex(cluster: u32, vid: u32 /*0..81*/) -> (pos_cam: vec3<f32>, normal: vec3<f32>, cell: vec2<u32>)
fn terrain_height(p: LatticePoint, level: u32, h_ref: f32) -> (h_rel: f32, normal: vec3<f32>)   // same function the clusters use
// cluster list + indirect args consumed by render-core's culling and visibility pass
```

CPU (Rust crate `stw-terrain`):

```text
fn height_at(lat: f64, lon: f64, level: u8) -> (h_ellipsoidal: f64, normal: DVec3)
fn height_at_key(face: u8, I: u64, J: u64, sub: DVec2, level: u8) -> (f64, DVec3)
fn slope_curvature_at(..) -> (slope_rad: f64, curvature: f64)
fn node_bounds(k: CellKey) -> (h_min: f64, h_max: f64)
```

Guarantees:
1. CPU `height_at` and GPU `terrain_height` agree within 1 mm + 10^-6 of the height (f64 vs f32 evaluation of the same function).
2. At a given level, the query returns the same surface the clusters render at that level (dependents that place objects choose the level; placing at the render level keeps grass on the visible ground).
3. Heights are ellipsoidal metres; orthometric height via `planet-shape`.
4. Consistency contract: for every node and its four children, the mean height over the node's footprint differs by at most 1% of the node's cell size, and the mean normal by at most 1 degree.
5. No holes: every visible part of the surface is covered every frame (ancestor fallback).

Not provided: flow accumulation, wetness index, insolation (those come from `data-pipeline`'s derive step at data levels).

## Budgets

Against the ARCHITECTURE §6 frame plan (Generation 1.5 ms, Culling + visibility buffer 2.0 ms, both shared by every geometry layer):

- **GPU time (worst point of The Dive, 447 m/s at 100 m):** generation 0.3 ms (of 1.5); selection and culling 0.2 ms plus rasterization 0.7 ms = 0.9 ms (of 2.0). Total 1.2 ms.
  - S1 measured generation at about 0.06 ms for about 190 new clusters per frame (flat procedural noise only; data reads and the curved mapping will cost more).
  - S1 measured drawing at 0.8 to 1.1 ms (warm clocks) for 2.8 to 4.2 M triangles at the 4 px target, with forward shading and no occlusion culling. **The 0.7 ms raster target is below what S1 measured**; it assumes occlusion culling (most terrain behind the near ridge at 100 m altitude is hidden) and visibility-buffer output instead of shading. At a 2 px target S1 drew 10 to 15 M triangles in 4.4 to 8.4 ms: unaffordable with hardware rasterization, so the target stays at 4 px until a software rasterizer for small triangles exists.
  - Terrain taking 0.9 of the shared 2.0 ms leaves 1.1 ms for grass, shrubs, trees and rocks. That split is probably wrong for vegetation-heavy views; it must be revisited when the first vegetation layer is measured.
  - CPU: S1's single-threaded CPU selection costs 10 to 14 ms per frame, alone more than the whole frame. Target: at most 0.2 ms CPU per frame for terrain (GPU-driven selection).
- **VRAM:** at most 384 MB: cluster pool at most 128 MB (131,072 slots x 81 vertices at no more than 12 bytes per vertex; S1 used 32 bytes, which is 340 MB) and data page cache at most 256 MB.
- **Disk (cached tiles, Phase 1):** at most 60 GB of the 150 GB world-data budget ([HARDWARE.md](../../docs/HARDWARE.md)). This rules out global 30 m data (see Open questions).

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `dive/terrain_px_error_p95` (geometric accuracy) | `dive-orbit-to-grass`, `valley-flyover`: rendered depth against a reference surface evaluated at level 32, converted to screen displacement | <= 4 px p95, <= 8 px max | not measured (S1 used cell size in px as a proxy) |
| `terrain/lidar_rmse_m` (data accuracy) | `valley-flyover` plus held-out UGRC lidar checkpoints in the area of interest, surface at data level | RMSE <= 0.15 m, abs(bias) <= 0.05 m | not measured |
| `terrain/crack_px_max` (correctness) | all Dive paths plus `terrain-face-edge` (new: flight across the face 4 / face 2 edge) | 0 px of background visible through the surface | not measured (S1 had no crack handling) |
| `terrain/consistency_height_bias` (consistency contract) | unit bench over 10^4 random nodes at every level, plus nodes along the Dive path | <= 1% of node cell size; mean normal <= 1 degree | not measured (S1's construction fails: +289 m at level 1) |
| `terrain/pop_px_p99` (temporal stability) | `dive-orbit-to-grass`: surface displacement between consecutive frames not explained by camera motion | <= 0.5 px p99 | not measured |
| `terrain/normal_err_deg` (numerical accuracy) | `twin-peaks-walk`: levels 24 to 31 at the summit against an f64 reference | <= 0.5 degrees | not measured |
| `terrain/spectrum_slope_err` (data accuracy of refinement; companion `terrain/spectrum_amp_err_db`) | offline: terrain-0007 validation windows, lidar block-averaged to 4 m, refined to 0.5 m, beta(1-4 m) compared with the real 0.5 m (`pipeline/studies/roughness/roughness.py`) | <= 0.3 and <= 3 dB (window-to-window spread); valley floor not gated below 4 m | baselines: cubic only 3.8 to 5.4; power law extrapolated from the data 0.40 to 1.50; measured class table 0.08 to 0.36 |
| `perf/terrain_ms_p99` (performance; sub-metrics `perf/terrain_select_ms_p99`, `perf/terrain_raster_ms_p99`) | `dive-orbit-to-grass` 447 m/s stress segment | <= 1.2 ms GPU (0.3 generation, 0.2 selection, 0.7 raster); <= 0.2 ms CPU | S1: about 0.06 + 0.8 to 1.1 ms GPU, 10 to 14 ms CPU (flat, no culling) |

## Reference material for evaluation

- Held-out UGRC 0.5 m lidar tiles and 3DEP checkpoints (never used as input for the tiles they test).
- USGS Historical Topographic Maps, for checking un-humaned areas such as Bingham Canyon.
- Reference photographs from Twin Peaks and the valley with known position and time (`bench/references/`, evaluation only).
- CDLOD paper (Strugar 2010), Outerra's data-then-fractal refinement, Cesium 3D Tiles screen-space error (research 02 §1).

## Open questions

1. **Addressing.** This spec uses `procgen-core`'s `CellKey` with 32 levels and S2-compatible geometry, not S2 cell ids. Contradicts the ARCHITECTURE §11 question 3 default.
2. **Generator signature.** Absolute evaluation (point 1 above) does not use `parent_payload` from ARCHITECTURE §4 and ADR 0002. Needs the ADR amendment proposed in `procgen-core`.
3. **Global 30 m data does not fit the Phase 1 disk budget.** Global land at 30 m is 1.66 x 10^11 samples, 331 GB as uncompressed u16 (computed); research 03 estimates GLO-30 at 0.5 to 1 TB as compressed GeoTIFF. The Phase 1 world-data budget is 150 GB in total. ROADMAP Phase 1 ("global 30 m data") and research 03 ("global 30 m to level 9 or 10") assume it fits. Proposal: global at about 90 m (37 GB uncompressed u16), 30 m over a western US corridor, 1 m and 0.5 m over the area of interest. Needs agreement with `data-pipeline`.
4. **Boundary with `terrain-micro`.** LAYERS.md gives `terrain-micro` "erosion detail below data resolution", which overlaps this layer's procedural refinement. Proposal: `terrain` owns the continuous height field at all levels; `terrain-micro` owns discrete objects (rocks, talus, pebbles) and may contribute a zero-mean displacement field through a published hook, so `terrain_height` stays the single source of truth for "where the ground is".
5. **Cliffs and overhangs.** A height field cannot represent them. Near-vertical granite in Little Cottonwood will show stretched triangles. Who owns cliff geometry (`terrain-micro`, `geology`, or a mesh extension here)?
6. **Raster cost at 4 px.** S1 already uses 0.8 to 1.1 ms; the 0.7 ms target depends on occlusion culling that does not exist yet. If it fails, either the far-field error target rises or ARCHITECTURE §6 gives geometry more than 2.0 ms.
7. **Appearance below 4 px.** Geometry stops at about 4 px per cell; finer shading detail (normals from octaves that are not tessellated) must come from per-pixel evaluation in material resolve. Contract between `terrain` and `materials` to be written.
8. **Data quality outside the lidar area.** GEDTM30 vs FABDEM vs Copernicus minus canopy height, benchmarked against 3DEP lidar in the Wasatch (research 03 open question 8).

## What remains unproven

S1 measured the easy case: one flat 131 km root, procedural noise only, per-node anchors computed on the CPU in f64 (precision not measured), CPU selection, no cracks handling, no morphing, no ellipsoid, no data, forward shading. Not yet shown: the cube-sphere mapping on the GPU, face edges, GPU-driven selection within 0.2 ms, crack-free morphing with 2:1 balance, data paging from the pipeline at 447 m/s, relative heights at 3,453 m, zero-mean refinement on top of data, the 0.7 ms raster target, and the consistency contract measured on real nodes.

## Log

- 2026-12-10: Spec written, M0 to M1 (claude-agent-specs-a). Grounded in S1 measurements (generation about 0.06 ms per frame, drawing 0.8 to 1.1 ms at 4 px, CPU selection 10 to 14 ms) and research 03 data facts. Follow-up tasks `terrain-0002` to `0008`.
- 2026-12-10: Roughness spectrum measured (`terrain-0007`, claude-agent-data): research 05; `terrain/spectrum_slope_err` defined with baselines; best simple refiner so far is a measured class slope with amplitude anchored to the data's own finest octave (not yet run as one method).
