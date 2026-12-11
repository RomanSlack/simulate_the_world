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
| `terrain/lidar_rmse_m` (data accuracy) | `valley-flyover` plus held-out UGRC lidar checkpoints in the area of interest, surface at data level | RMSE <= 0.15 m, abs(bias) <= 0.05 m | valley (2023 SLCo lidar): RMSE 0.059 m, bias +0.0003 m; mountains (2020 QL1): RMSE 0.107 m, bias -0.0004 m; 482,837 checkpoints (USGS 3DEP 1 m posts, not UGRC), `terrain-metrics lidar`. Floor from neighbour interpolation alone: 0.045 / 0.080 m |
| `terrain/crack_px_max` (correctness) | all Dive paths plus `terrain-face-edge` (new: flight across the face 4 / face 2 edge) | 0 px of background visible through the surface | not measured (S1 had no crack handling) |
| `terrain/consistency_height_bias` (consistency contract) | unit bench over 10^4 random nodes at every level, plus nodes along the Dive path | <= 1% of node cell size; mean normal <= 1 degree | not measured (S1's construction fails: +289 m at level 1) |
| `terrain/pop_px_p99` (temporal stability) | `dive-orbit-to-grass`: surface displacement between consecutive frames not explained by camera motion | <= 0.5 px p99 | not measured |
| `terrain/normal_err_deg` (numerical accuracy) | `twin-peaks-walk`: levels 24 to 31 at the summit against an f64 reference | <= 0.5 degrees | 0.0033 deg max over levels 24 to 31 (GPU kernel read back vs f64, `terrain-metrics normal`); negative control with absolute f32 heights at level 32: up to 8.5 deg (median 2.9) |
| `terrain/spectrum_slope_err` (data accuracy of refinement; companion `terrain/spectrum_amp_err_db`) | offline: terrain-0007 validation windows, lidar block-averaged to 4 m, refined to 0.5 m, beta(1-4 m) compared with the real 0.5 m (`pipeline/studies/roughness/roughness.py`) | <= 0.3 and <= 3 dB (window-to-window spread); valley floor not gated below 4 m | baselines: cubic only 3.8 to 5.4; power law extrapolated from the data 0.40 to 1.50; measured class table 0.08 to 0.36 |
| `perf/terrain_ms_p99` (performance; sub-metrics `perf/terrain_select_ms_p99`, `perf/terrain_raster_ms_p99`) | `dive-orbit-to-grass` 447 m/s stress segment | <= 1.2 ms GPU (0.3 generation, 0.2 selection, 0.7 raster); <= 0.2 ms CPU | S1: about 0.06 + 0.8 to 1.1 ms GPU, 10 to 14 ms CPU (flat, no culling). Real terrain (`terrain-bench`, S1 path moved to Twin Peaks, 1080p, 4 px, 30,400 clusters p50): generation p99 0.13 ms at 447 m/s, an upper bound because the GPU idled at 210 MHz between frames; 0.074 ms max on the 40 full-clock frames (descent). Forward draw 0.18 ms p50 on full-clock frames. CPU selection 370 ms p50 at load 50 (CPU, not GPU-driven). **Selection, GPU-driven (`terrain-0003`, `terrain-select-bench`, same path, every frame, L40S at 2,520 MHz): 0.130 ms p99 GPU at 447 m/s (0.122 p50; 0.153 p99 over the whole path), CPU selection 0.035 ms p99.** Terrain CPU in total (residency: page uploads, slots, generation jobs) 0.92 ms p99 at 447 m/s, over the 0.2 ms target. Not yet measured on the 4070 SUPER |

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

## Implementation (terrain-0002, terrain-0005, terrain-0003)

Crate `stw-terrain` (`layers/terrain/`). What exists, and where it departs from the normative section above:

- **Pages** (`tools/build_pages.py`, stand-in for the `data-pipeline` pyramid, which does not exist yet; output `$STW_DATA/derived/terrain/v1/`, never in git). Cell-aligned to `CellKey` at cell centres: ETOPO 2022 60 arc-second at level 11 on all six faces (about 3 km), Copernicus GLO-30 3 x 3 degrees around the AOI at level 19 (about 12 m), USGS 3DEP 1 m lidar tiles x43y450 and x44y450 (20 x 10 km, Twin Peaks, Big and Little Cottonwood mouths) at level 23 (about 0.75 m). Lidar edges feather to upsampled Copernicus over 16 samples. Every coarser level 6 to 22 is the area-weighted mean of the next finer one (normative point 2). Pages are 64 x 64 samples plus a 2-sample border, u16 with per-page offset and scale (worst quantization step reported in `index.json`).
- **Datum chain**, end to end, all to WGS84 ellipsoidal heights realised as ITRF2014 at epoch 2020.0:
  1. ETOPO 2022 and Copernicus GLO-30: orthometric EGM2008 heights; add EGM2008 N (2.5 arc-minute grid, PROJ `us_nga_egm08_25.tif`). Copernicus is also shifted 2.1 m west, 0.6 m south and lowered 1.2 m, the offsets S4 measured against lidar over bare ground.
  2. 3DEP 2020 QL1 (mountains): NAVD88 + GEOID12B (`us_noaa_g2012bu0.tif`) gives NAD83(2011) ellipsoidal heights. 3DEP 2023 Salt Lake County (valley, used where 2020 has no data): NAVD88 + GEOID18 (`us_noaa_g2018u0.tif`).
  3. NAD83(2011) to ITRF2014 at 2020.0: PROJ time-dependent Helmert, EPSG:6319 to EPSG:7912, `only_best`, network off. In the AOI this moves heights by -0.70 m mean (measured on the checkpoints) and positions by about 1 m.
  4. Planet-shape treats the result as WGS84 (G2139 and ITRF2014 agree to about 1 cm).
  The pipeline spec proposes ITRF2020 at 2020.0; the difference from ITRF2014 is millimetres to a centimetre here. Unify when `data-pipeline` lands.
- **Height function** (`src/height.rs`, shader `shaders/terrain.slang`, the same function on CPU in f64 and GPU in f32). For a vertex at level V: P = the deepest page level <= V that has a page at that point; heights = Catmull-Rom (C1) of the page samples minus the cluster's `h_ref`, plus zero-mean gradient-noise octaves only for wavelengths finer than the data (`w` from `33 - V` to `32 - P`). Octave amplitude follows the research 05 power law (0.047 m RMS at 1.41 m, exponent 1.07, capped at 256 m), times a slope factor clamp(slope / 0.7, 0.1, 1) (steep ground is rough, the valley floor is smooth). Nothing procedural is added at or above data resolution, so the lidar is reproduced exactly at level 23.
- **Refinement noise and ADR 0009.** The single noise call is `refine_noise` (shader) and `height::refine_noise` (CPU). It is still procgen-core's 2D per-face `gnoise`, which accepted ADR 0009 deprecates for surface fields (it kinks normals by up to 43 degrees across cube edges). The swap to `gnoise3` at the planet-fixed base-surface point is confined to those two functions plus their inputs (an ECEF base-surface offset per vertex and an integer anchor point); it is written up as a note in `terrain-0006`. Vertex inputs are already canonical within a face: every vertex is evaluated from its own integer finest-unit coordinates (face, I, J), so two clusters sharing a vertex pass bit-identical inputs. Across a face edge the same vertex has two (face, I, J) names; that canonicalization is still to do (the AOI is 246 km from the nearest edge).
- **Vertices**: 8 bytes (f32 height relative to `h_ref`, octahedral snorm16 x 2 normal in face-local axes). Positions are rebuilt in the vertex shader from `planet-shape`'s `rel_offset` (normative point 5). Normals come from analytic derivatives of the interpolant and octaves, with tangents through `rel_offset` (point 6).
- **Selection, GPU-driven** (`terrain-0003`; `src/gpu_select.rs`, `shaders/select.slang`, `TerrainGpu::new_gpu_driven` + `prepare_gpu`): S1b's scheme on the real cube-sphere. The GPU walks the quadtree from the 384 pinned level-3 clusters, finds each node's data page through a GPU hash table of resident pages (walking down from the parent's page; the pyramid nests, checked by a test), bounds it from per-page min/max tables (`terrain.page_bounds`, built when a page arrives), builds the bounding sphere from integers with `planet_shape.camera_rel` and the camera cell (`core-coords-0004`), culls against the 4 side planes and the horizon sphere, splits while the cell is larger than 4 px at the sphere's nearest point, and writes the instance list and indirect draw itself. Residency: a parent splits for drawing only if every visible child's cluster is resident, otherwise it draws itself (nearest resident ancestor, never a hole) and its children continue as non-drawable nodes, so the whole missing path is requested in one frame. Requests, page requests and last-used stamps come back through a 4-entry ring of mapped buffers 1 to 3 frames later; the CPU only uploads pages, allocates and evicts slots (child table mirrored by edits) and builds generation jobs. Speed comes from one indirect dispatch per **three** levels: 84 threads per node evaluate all descendants down to three levels below at once, kept only where every ancestor in between splits (a level costs one node evaluation's latency, not its work), and dispatches stop 2 levels below the deepest split level of the latest readback. The CPU reference (`select::select`, f64) applies the same rule (same page walk, bounds, 18-point sphere, 4 planes, `h_ref` quantized to 1/256 m); 2:1 balance is not enforced, it holds by construction on every measured frame (see Metrics). The split rule is still projected cell size, not a screen-space geometric error (point 8). The CPU path (`select` + `prepare`) stays for `terrain-bench`, `terrain-render` and `lighting-gi`'s horizon bench.
- **Cracks**: skirts (32 extra vertices per cluster, lowered by 3 cells) instead of CDLOD morphing (point 7, task `terrain-0004`), so level changes can pop.
- **Rendering**: two passes in `render-core`'s frame graph, `terrain.generate` (compute, one dispatch for all new clusters) and `terrain.draw_forward` (forward Lambert shading: fixed sun, sky ambient, exponential-atmosphere haze, grey neutral albedo by slope). This forward pass is a debug stand-in for the visibility buffer and material resolve, which do not exist yet.
- **Paging**: a page pool on the GPU (16,384 slots, 9.2 KB each, 151 MB) with levels <= 9 pinned; per-frame upload budget; a cluster whose page is missing is generated from the deepest resident ancestor page and regenerated when the page arrives (counted as a fallback, never a hole).

Proposals for other layers (not done here, per the stay-inside-your-layer rule):
- `procgen-core`: terrain's layer id is 9 from procgen-core's table (ADR 0015, `procgen-core-0010`; was an ad hoc 3, which the table gives `streaming`).
- `data-pipeline`: adopt `tools/build_pages.py`'s page format and datum chain or replace both; the 11 cm step between the 2020 and 2023 lidar is not feathered and the Bingham-style quarry at the Big Cottonwood mouth is not un-humaned.

## What remains unproven

Shown by `terrain-0002/0005`: the cube-sphere mapping on the GPU, real data with a documented datum chain, relative heights at 3,453 m, a first zero-mean refinement below data resolution, paging at 447 m/s with ancestor fallback. Shown by `terrain-0003`: GPU-driven selection within 0.2 ms GPU on S1's path (L40S) with the CPU reference's leaves and 2:1 balance on every compared frame. Not yet shown: face edges (no data crosses one; the refinement still uses 2D face noise), the selection on the reference GPU (4070 SUPER), terrain CPU work within 0.2 ms per frame (residency job building is 0.87 ms p99 at 447 m/s), a screen-space geometric error criterion, crack-free morphing on the 2:1 balanced cut, the 0.7 ms raster target, the consistency contract measured on real nodes, and the pipeline's own pyramid.

## Log

- 2026-12-10: Spec written, M0 to M1 (claude-agent-specs-a). Grounded in S1 measurements (generation about 0.06 ms per frame, drawing 0.8 to 1.1 ms at 4 px, CPU selection 10 to 14 ms) and research 03 data facts. Follow-up tasks `terrain-0002` to `0008`.
- 2026-12-10: Roughness spectrum measured (`terrain-0007`, claude-agent-data): research 05; `terrain/spectrum_slope_err` defined with baselines; best simple refiner so far is a measured class slope with amplitude anchored to the data's own finest octave (not yet run as one method).
- 2026-12-10: `terrain-0002` and `terrain-0005` (claude-agent-terrain): crate `stw-terrain` renders the real Wasatch on the WGS84 cube-sphere from ETOPO 2022, Copernicus GLO-30 and USGS 3DEP 1 m lidar (gallery 260 to 268). `terrain/lidar_rmse_m` valley 0.059 m, bias +0.0003 m (mountains 0.107 m); NAD83-as-WGS84 injection gives +0.56 m bias, caught. `terrain/normal_err_deg` 0.0033 deg at the summit over levels 24 to 31; absolute f32 control up to 8.5 deg at level 32. S1's camera path moved to Twin Peaks (1,100 frames, 447 m/s at 100 m, landing to 2 m): 0 holes; page fallbacks only on the cold first frame (1,648, upload budget 64), none at 447 m/s; generation p99 0.13 ms (upper bound, low clocks). Maturity stays M1: CPU selection (100 to 700 ms per frame at load 50) breaks the frame budget until `terrain-0003`.
- 2026-12-11: `procgen-core-0010` (claude-agent-ids): `height::LAYER_ID` now comes from procgen-core's layer id table, 9 instead of the ad hoc 3 (the table's `streaming`), so the procedural detail octaves below data resolution are re-rolled (same spectrum, different phases). `terrain/lidar_rmse_m` identical (valley 0.0586 m, mountains 0.1066 m; level 23 has no octaves); `terrain/normal_err_deg` 0.0033 deg before and after (0.003326 to 0.003350).

- 2026-12-11: `terrain-0003` (claude-agent-terrain2): GPU-driven selection (`terrain-select-bench`, S1's path at Twin Peaks, 1080p, 4 px, L40S at 2,520 MHz). `perf/terrain_select_ms_p99` 0.130 ms GPU at 447 m/s (0.153 ms over the whole path), 0.035 ms CPU. Leaves against the f64 CPU reference on 100 frames after page residency settles: 2,842,050 vs 2,842,046; 7 nodes decided differently (11 GPU-only and 7 CPU-only leaves), each within 2.1e-5 (relative) of the split threshold or a culling plane, so the difference is f32 rounding at a decision boundary: one level at a node within 2.1e-5 of 4 px, or a node whose bounding sphere reaches into the view (or above the horizon) by less than 2.1e-5 of its radius. 2:1 balance violations 0 on both cuts; holes 0 and overlaps 0 on every compared frame straight after a jump (1.9% of drawn clusters were ancestors standing in); on the path, ancestor fallback 0.9% of drawn clusters p50, 1.7% p99 at 447 m/s. The climb from 0.249 ms is in `experiments.jsonl` (the win: evaluating three levels per dispatch side by side). Open: terrain CPU total 0.92 ms p99 at 447 m/s (residency, not selection); not yet timed on the 4070 SUPER. Gallery 660, 661. Maturity stays M1 until `terrain-0004` and `terrain-0008`.
