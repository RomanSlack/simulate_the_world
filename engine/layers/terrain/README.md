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
terrain.normal   Rgb10a2Unorm   per pixel of the forward pass (terrain-0025, ADR 0028 Proposed):
                                xyz = 0.5 + 0.5 x the unit normal terrain.color was lit with (ECEF axes;
                                terrain-0026: the data surface at levels V + 1 and V + 2 from the cluster's
                                normal tile, footprint-blended with the interpolated vertex normal);
                                w = 1 ground and `app.blocks`, 2/3 a loose stone (`terrain_micro.talus`); sky (0, 0, 0, 0)
```

Read `terrain.normal`, not a normal from `vis.depth`, wherever terrain's shade is divided back to an albedo or detail is tilted off the ground. Terrain stops refining at level 32 (2.3 mm cells). At 2 cm, those mesh faces are about 100 px across and differ from the shading normal by up to about 0.1 rad.

Frame textures for other layers. The resource name and format are the contract; `stw_terrain::gpu` holds them as constants, so that a Rust user need not repeat the string. Other layers use only the constants named here; the rest of that module (`SLOTS`, `VERTICES`, ...) is for terrain itself and for the app that drives it.

| Constant (`stw_terrain::gpu`) | Resource, format | What it gives | Who uses it |
|---|---|---|---|
| `NORMAL`, `NORMAL_FORMAT` | `terrain.normal`, `Rgb10a2Unorm`, render size | Encoding above. Decode `2 xyz - 1` only where w > 0.5. It leaves out the snow bed's slope. `app.blocks` and the stones of `terrain-micro` draw over `terrain.color`, `terrain.normal` and `terrain.depth` together, so there it is the stone's normal. Test w > 0.5 for "drawn", never w == 1; geology takes 0.5 < w < 0.9 as "stone" and then reads the weathering of its face (0 fresh to 1 lichen) from the alpha of `terrain.color` (copied to `app.surface_ldr`), which is 1 on the ground. | flowers (far bloom drifts: slope limit and foreshortening), terrain-micro, geology, materials, snow-ice, lighting-gi, apps/stw |
| `COLOR`, `COLOR_FORMAT`, `DEPTH` | `terrain.color`, `Rgba8UnormSrgb`; `terrain.depth`, `Depth32Float`, reversed Z, 0 is sky; render size | Terrain's own shade and depth, stones included, before any plant. `app.terrain_bridge` copies both to `app.surface_ldr` and `vis.depth`, so the formats must stay equal. | materials (colour), geology (alpha, through that copy), water-rivers and wetland (ground depth), apps/stw; grass, flowers and micro-plant take `COLOR_FORMAT` to draw into `app.surface_ldr` |
| `SNOW_BED` | `terrain.snow_bed`, `Rgba16Float`, 512 x 512 | Snow relief around the eye, 12.8 m wide, 2.5 cm per texel (ADR 0062, Proposed). Channels and rules below. | terrain creates the texture, snow-ice fills it (`snow_ice.bed`); read by terrain's own draw, grass (blade draw: where a stem leaves the snow, how far a tread flattens it), snow-ice, apps/stw (blowing snow) |

`terrain.snow_bed`, normative:
- r: height of the snow surface over the flat snow plane, metres, signed, between -0.75 and +0.65 of the snow depth. g: compression by a footstep, 0 to 1. b: snow moved by wind, metres, positive where it gathers. a: 2 x (footstep slot, counted from 1; 0 is none) + shelter behind grass tufts, 0 to 1. Read a with `Load`, never filtered.
- Lookup: uv = (dot(bed[0], (p, 1)), dot(bed[1], (p, 1))), p in metres from the camera, ECEF axes. The two rows come from `SnowIce::prepare_bed` each frame; the app hands the same rows to every reader (`TerrainGpu::bed`, `GrassFrame::bed`, the blowing snow).
- `bed[0].w == 0` means off (snow under 1 mm, eye 7 m or more above the ground, no snow layer). The texture then keeps old contents, so a reader tests the row first.
- Every reader fades by `1 - smoothstep(4, 6, distance from the eye in m)`. Another fade in one of them parts the grass from the snow it stands in.
- `height_at` and the walker's collision do not contain it.

Changing a format, channel, the window size, the fade or the normal's encoding needs terrain, snow-ice, grass, flowers and apps/stw in the same change.

CPU (Rust crate `stw-terrain`):

```text
fn height_at(lat: f64, lon: f64, level: u8) -> (h_ellipsoidal: f64, normal: DVec3)
fn height_at_key(face: u8, I: u64, J: u64, sub: DVec2, level: u8) -> (f64, DVec3)
fn elevation_at(lat: f64, lon: f64, level: u8) -> f64  // height_at's height to the bit, no normal
fn elevation_at_key(face: u8, I: u64, J: u64, sub: DVec2, level: u8) -> f64
fn slope_curvature_at(..) -> (slope_rad: f64, curvature: f64)
fn node_bounds(k: CellKey) -> (h_min: f64, h_max: f64)
// terrain-0011: diffuse land albedo (linear, 630 / 550 / 445 nm, ADR 0016), `Terrain::albedo`
fn AlbedoStore::at_normal(n: DVec3, level: u8) -> Option<([f32; 3] rgb, f32 land_coverage)>
fn AlbedoStore::regional_mean(lat_rad: f64, lon_rad: f64, radius_m: f64) -> ([f32; 3], f32 land_share)  // water 0.06 off land
```

Guarantees:
1. CPU `height_at` and GPU `terrain_height` agree within 1 mm + 10^-6 of the height (f64 vs f32 evaluation of the same function).
2. At a given level, the query returns the same surface the clusters render at that level (dependents that place objects choose the level; placing at the render level keeps grass on the visible ground).
3. Heights are ellipsoidal metres; orthometric height via `planet-shape`.
4. Consistency contract: for every node and its four children, the mean height over the node's footprint differs by at most 1% of the node's cell size, and the mean normal by at most 1 degree.
5. No holes: every visible part of the surface is covered every frame (ancestor fallback).

`terrain.drainage` Rgba8Unorm, 1024 x 1024 cells of level 19 around the camera (ADR 0104, Proposed): r = log2(contributing area in cells) / 16, g = 0.5 + relief / 80 m, ba = 0.5 + 0.5 x the downhill direction (east, north). `terrain.color` is lit with linear Rec.709 since ADR 0104 (the pages hold bands), and slopes over about 14 degrees carry the slope cover.

Not provided: wetness index, insolation (those come from `data-pipeline`'s derive step at data levels).

## Budgets

Against the ARCHITECTURE §6 frame plan (Generation 1.5 ms, Culling + visibility buffer 2.0 ms, both shared by every geometry layer):

- **GPU time (worst point of The Dive, 447 m/s at 100 m):** generation 0.3 ms (of 1.5); selection and culling 0.2 ms plus rasterization 0.7 ms = 0.9 ms (of 2.0). Total 1.2 ms.
  - S1 measured generation at about 0.06 ms for about 190 new clusters per frame (flat procedural noise only; data reads and the curved mapping will cost more).
  - Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450), all terrain passes: vv001 0.91 / 0.92, valley-trees 0.71 / 0.73, vv009 0.69 / 0.70, olympus-air 0.60 / 0.62, owner 0.49 / 0.50, Dive at 88 m 0.56 / 0.57, summit 0.90 / 0.91. A still camera generates no new nodes. The RTX 4070 SUPER has not been timed on this build.
  - S1 measured drawing at 0.8 to 1.1 ms (warm clocks) for 2.8 to 4.2 M triangles at the 4 px target, with forward shading and no occlusion culling. **The 0.7 ms raster target is below what S1 measured**; it assumes occlusion culling (most terrain behind the near ridge at 100 m altitude is hidden) and visibility-buffer output instead of shading. At a 2 px target S1 drew 10 to 15 M triangles in 4.4 to 8.4 ms: unaffordable with hardware rasterization, so the target stays at 4 px until a software rasterizer for small triangles exists.
  - Terrain taking 0.9 of the shared 2.0 ms leaves 1.1 ms for grass, shrubs, trees and rocks. That split is probably wrong for vegetation-heavy views; it must be revisited when the first vegetation layer is measured.
  - CPU: S1's single-threaded CPU selection costs 10 to 14 ms per frame, alone more than the whole frame. Target: at most 0.2 ms CPU per frame for terrain (GPU-driven selection).
- **VRAM:** counts every terrain buffer and texture (restated 2026-12-12; the old 384 MB line counted only the cluster pool and page cache and predates albedo and GPU selection). Today, by allocation size with terrain-0026: about 474 MB. Data pages 151.5, cluster vertices 127.4 (131,072 slots x 81 vertices x 12 bytes), albedo atlas 66.6, normal tiles 35.7 (terrain-0026), slot records 23.1, page bounds 21.0, generation jobs 20.9 (65,536 x 320 bytes), selection edits 8.4, readback ring 5.6, leaves 4.2, and under 2.1 each for instances, child links, lists, slot meta, page info and table, stamps and requests. Target 400 MB with the tiles (terrain-0027: trim jobs, edits and page bounds to measured high-water marks). Render targets (colour, depth, normal: 25 MB at 1080p) are not counted here.
- **Disk (cached tiles, Phase 1):** at most 60 GB of the 150 GB world-data budget ([HARDWARE.md](../../docs/HARDWARE.md)). This rules out global 30 m data (see Open questions).

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `dive/terrain_px_error_p95` (geometric accuracy) | `dive-orbit-to-grass`, `valley-flyover`: rendered depth against a reference surface evaluated at level 32, converted to screen displacement | <= 4 px p95, <= 8 px max | not measured (S1 used cell size in px as a proxy) |
| `terrain/lidar_rmse_m` (data accuracy) | `valley-flyover` plus held-out UGRC lidar checkpoints in the area of interest, surface at data level | RMSE <= 0.15 m, abs(bias) <= 0.05 m | valley (2023 SLCo lidar): RMSE 0.059 m, bias +0.0003 m; mountains (2020 QL1): RMSE 0.107 m, bias -0.0004 m; 482,837 checkpoints (USGS 3DEP 1 m posts, not UGRC), `terrain-metrics lidar`. Floor from neighbour interpolation alone: 0.045 / 0.080 m **v4 (terrain-0018, 6,932,331 checkpoints): all 0.053 m, bias -0.00002 m; per project 2020 QL1 0.079, 2023 SLCo 0.034, 2018 QL1 0.065, 2018 QL2 0.067, 2023 USFS R4 0.041 m.** These checkpoints are 1 m posts of the same projects, so they test resampling, not independent truth. |
| `terrain/crack_px_max` (correctness) | all Dive paths plus `terrain-face-edge` (new: flight across the face 4 / face 2 edge) | 0 px of background visible through the surface | **`terrain-0004` (`terrain-crack-bench`, 960 x 540, magenta background, every 10th or 20th frame, real frame loop, L40S): 0 px on S1's path (110 frames) and `terrain-face-edge` (90), 0 px on `dive-orbit-to-summit` below 1,000 km (170 frames).** **`terrain-0010`: 0 px above 7,000 km on `dive-orbit-to-summit`, `dive-orbit-to-valley` and `dive-orbit-to-valley-wgs84` (73 measured frames each from 9,990 km down to 7,000 km, 100 down to 3,435 km; was 522, 524 and 520 px), and globe coverage (`stw_terrain::coverage`, every pixel whose ray hits the WGS84 ellipsoid lowered 11 km shows terrain) 0 uncovered px on every measured frame (was about 54,800 of 123,100 at 10,000 km).** Not 0 yet: residency transients (stale clusters from a coarser page, parents standing in for missing children) 45 px on `stress-1000mph-100m`, 341 px on `dive-orbit-to-valley` at 5.4 km, 0 px at the same frames once residency settles. Without skirts (morph only): S1 46 px max, 2.0 px mean per frame (151 and 46.6 without morph) |
| `terrain/consistency_height_bias` (consistency contract) | unit bench over 10^4 random nodes at every level, plus nodes along the Dive path | <= 1% of node cell size; mean normal <= 1 degree | not measured (S1's construction fails: +289 m at level 1) |
| `terrain/pop_px_p99` (temporal stability) | `dive-orbit-to-grass`: surface displacement between consecutive frames not explained by camera motion | <= 0.5 px p99 | **`terrain-0004`: p99 over covered pixels 0.067 px on S1's path (0.190 without morph), 0.0064 `dive-orbit-to-summit` (0.034), 0.0032 `dive-orbit-to-valley` (0.021), 0.0015 stress (0.0016), 0.0026 `terrain-face-edge` (0.013); p99.9 on S1 after residency settles 0.059 px (0.223).** Measured as the depth change between the previous frame's clusters and this frame's, both drawn from this camera, converted to screen motion along the surface normal; visibility changes (silhouettes, previous frustum) excluded and counted |
| `terrain/normal_err_deg` (numerical accuracy) | `twin-peaks-walk`: levels 24 to 31 at the summit against an f64 reference | <= 0.5 degrees | 0.052 deg max over levels 24 to 31 since `terrain-0004` (12-bit octahedral normals in the 12-byte vertex; was 0.0033 deg with 16-bit); the parent-level normals the morph blends to: 0.058 deg max, parent-level heights within 0.93 mm (GPU kernel read back vs f64, `terrain-metrics normal`, levels 20 to 32); negative control with absolute f32 heights at level 32: up to 8.5 deg (median 2.9) |
| `terrain/spectrum_slope_err` (data accuracy of refinement; companion `terrain/spectrum_amp_err_db`) | offline: terrain-0007 validation windows, lidar block-averaged to 4 m, refined to 0.5 m, beta(1-4 m) compared with the real 0.5 m (`pipeline/studies/roughness/roughness.py`) | <= 0.3 and <= 3 dB (window-to-window spread); valley floor not gated below 4 m | baselines: cubic only 3.8 to 5.4; power law extrapolated from the data 0.40 to 1.50; measured class table 0.08 to 0.36 |
| `terrain/albedo_err` (data accuracy of colour; terrain-0011) | offline, `tools/build_albedo.py` (`index.json` metrics): AOI level 18 community model against MODIS 500 m pixels of natural ground in held-out 8 x 8 pixel blocks (30%); pages against the held-out year 2023; overview /8 against full resolution | not set (first measurement) | **community model held-out RMSE R/G/B 0.022 / 0.017 / 0.012 (constant baseline 0.043 / 0.034 / 0.024), bias -0.001; level 14 pages vs 2023 0.019 / 0.016 / 0.016 (13 to 21%, the year-to-year floor, pages equal the 2019 to 2022 composite there); level 11 from /8 overviews vs full resolution 0.012 / 0.010 / 0.008.** Against MCD43A4 NBAR, not the MCD43A3 white-sky albedo the task names (Earthdata login). **June set (`terrain-0016`, v2-june): community model 0.027 / 0.020 / 0.015 (constant 0.052 / 0.036 / 0.029); level 14 vs June 2023 0.020 / 0.017 / 0.015 (12 to 17%); overview 0.014 / 0.011 / 0.010.** **v3-june (`terrain-0017`): HLS 30 m vs MODIS at 500 m, calibrated RMSE 0.016 / 0.015 / 0.012 (gain 0.97 / 0.98 / 0.88); community model at 33 m held-out 0.041 / 0.031 / 0.023 (constant 0.060 / 0.045 / 0.034); HLS 2020-2022 vs June 2023 at 33 m 0.029 / 0.024 / 0.020.** **v4-june (`terrain-0022`): held-out 2023 correlation of red reflectance with cos i, weighted over communities, 0.087 -> 0.025 (barren 0.43 -> 0.06); Olympus barren red at cos i 0.3 to 0.5 0.073 -> 0.177 (sunlit 0.185 -> 0.197).** |
| `perf/terrain_ms_p99` (performance; sub-metrics `perf/terrain_select_ms_p99`, `perf/terrain_raster_ms_p99`) | `dive-orbit-to-grass` 447 m/s stress segment | <= 1.2 ms GPU (0.3 generation, 0.2 selection, 0.7 raster); <= 0.2 ms CPU | S1: about 0.06 + 0.8 to 1.1 ms GPU, 10 to 14 ms CPU (flat, no culling). Real terrain (`terrain-bench`, S1 path moved to Twin Peaks, 1080p, 4 px, 30,400 clusters p50): generation p99 0.13 ms at 447 m/s, an upper bound because the GPU idled at 210 MHz between frames; 0.074 ms max on the 40 full-clock frames (descent). Forward draw 0.18 ms p50 on full-clock frames. CPU selection 370 ms p50 at load 50 (CPU, not GPU-driven). **Selection, GPU-driven (`terrain-0003`, `terrain-select-bench`, same path, every frame, L40S at 2,520 MHz): 0.130 ms p99 GPU at 447 m/s (0.122 p50; 0.153 p99 over the whole path), CPU selection 0.035 ms p99.** Terrain CPU in total (residency: page uploads, slots, generation jobs) 0.92 ms p99 at 447 m/s, over the 0.2 ms target. **`terrain-0014`, engine `bench full`, RTX 4070 SUPER: terrain residency p99 0.24 ms on `dive-orbit-to-summit` (was 19 to 26 ms spikes from a blocking readback wait), 3.2 ms on `valley-walk` (1.9 ms on frames without run-queue wait; cluster pool full, about 200 regenerations per frame)** |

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
9. **Residency off the render thread (open idea, terrain-0023 option 7).** After 0023 the spin residency p99 is 3.3 to 3.8 ms on the L40S, mostly job setup and slot bookkeeping (about 1 us per cluster at about 3,500 clusters per frame). Two ways to remove it from the render thread: do job setup and allocation on a worker with one frame of latency (the GPU already tolerates one frame of missing clusters through the ancestor fallback), or allocate slots on the GPU (an append-consume free list written by the select pass). Not pursued: the live app is far from CPU-bound (lead, 2026-12-12). Measure with `res_parts` before and after.
10. **Valley-floor roughness of the un-humaned disc (terrain-0013).** v4n uses research 05's valley-floor row (Utah Lake margin flats) at regional slopes under 0.5 deg, blended to the alluvial-fan row at 2 deg; the disc (about 1 deg) ends 51% planar on 8 m blocks (2 cm), the graded city 22%, natural foothill ground 0.4 to 1.4%. Check against an undisturbed alluvial surface at about 1 deg (research 05 has none at that slope yet); NLCD "natural" ground near the valley is levelled fields and fill.

## Implementation (terrain-0002, terrain-0005, terrain-0003, terrain-0004, terrain-0010)

Crate `stw-terrain` (`layers/terrain/`). What exists, and where it departs from the normative section above:

- **Pages** (`tools/build_pages.py`, stand-in for the `data-pipeline` pyramid, which does not exist yet; output `$STW_DATA/derived/terrain/v1/`, never in git). Cell-aligned to `CellKey` at cell centres: ETOPO 2022 60 arc-second at level 11 on all six faces (about 3 km), Copernicus GLO-30 3 x 3 degrees around the AOI at level 19 (about 12 m), USGS 3DEP 1 m lidar tiles x43y450 and x44y450 (20 x 10 km, Twin Peaks, Big and Little Cottonwood mouths) at level 23 (about 0.75 m). Lidar edges feather to upsampled Copernicus over 16 samples. Every coarser level 6 to 22 is the area-weighted mean of the next finer one (normative point 2). Pages are 64 x 64 samples plus a 2-sample border, u16 with per-page offset and scale (worst quantization step reported in `index.json`). **v2** (`terrain-0004`, `tools/reborder_pages.py`, what `PageStore::default_dir` reads): v1 with borders that make the surface continuous across cube-face edges (the neighbour face's samples mirrored by index, so both faces' Catmull-Rom stencils on the edge are the same samples) and across data-coverage edges (border from the coarser levels' surface where the neighbour page is missing, interior feathered into it over 4 cells). Face-edge step (`terrain-metrics seam`, 600 points on the face 4 / 2 edge): 0.062 m max where both faces have the same data level (v1: 27 m median, 892 m max), 6.7 m p99 and 20 m max where level 12 meets level 11 at the edge (Catmull-Rom upsampling error). `terrain/lidar_rmse_m` unchanged.
- **Pages v4** (`terrain-0018`, what `PageStore::default_dir` reads; falls back to v2 with a notice where v4 is missing): the same build with `build_pages.py --lidar lidar_v4.json` (a manifest of 49 USGS TNM 1 m files with URLs, project, geoid and priority; it and the files' sha256 sit next to the pages as `v4/lidar_v4.json` and `v4/lidar_sha256.txt`) over 29 tiles x39 to x44, y448 to y453: the Valley View viewshed (569 of the 632 km2 visible from the standpoint at 2 to 60 km, 146 of the 170 km2 steeper than 15 deg). Where projects overlap the first listed wins: UT_StatewideNCentral_2020 (6 tiles, GEOID12B), UT_2023SaltLakeCo_C24 (23, GEOID18), UT_Central_QL1_2018 (4, GEOID12B), UT_Central_QL2_2018 (10, Oquirrhs, GEOID12B), NV_USFSR4_D23 (6, GEOID18). Raw lidar only: terrain-0013's un-humaned floor (v3) is not in it. 7.6 GB (L23 549,474 pages, 5.1 GB), built on the pod in 2,180 s plus the reborder. Not covered: x37y452-454 (west of the Oquirrhs, 9.0 km2 steep), x39y453 to x41y454 (north valley; x39y453 has no 1 m data), y446-447 (south). Bare earth instead of the Copernicus surface model also removes the 1 km "rise" in front of the standpoint (buildings and trees) and moves the ground there by -0.47 to +1.64 m (valley-walk re-baked).
- **Datum chain**, end to end, all to WGS84 ellipsoidal heights realised as ITRF2014 at epoch 2020.0:
  1. ETOPO 2022 and Copernicus GLO-30: orthometric EGM2008 heights; add EGM2008 N (2.5 arc-minute grid, PROJ `us_nga_egm08_25.tif`). Copernicus is also shifted 2.1 m west, 0.6 m south and lowered 1.2 m, the offsets S4 measured against lidar over bare ground.
  2. 3DEP 2020 QL1 (mountains): NAVD88 + GEOID12B (`us_noaa_g2012bu0.tif`) gives NAD83(2011) ellipsoidal heights. 3DEP 2023 Salt Lake County (valley, used where 2020 has no data): NAVD88 + GEOID18 (`us_noaa_g2018u0.tif`).
  3. NAD83(2011) to ITRF2014 at 2020.0: PROJ time-dependent Helmert, EPSG:6319 to EPSG:7912, `only_best`, network off. In the AOI this moves heights by -0.70 m mean (measured on the checkpoints) and positions by about 1 m.
  4. Planet-shape treats the result as WGS84 (G2139 and ITRF2014 agree to about 1 cm).
  The pipeline spec proposes ITRF2020 at 2020.0; the difference from ITRF2014 is millimetres to a centimetre here. Unify when `data-pipeline` lands.
- **Height function** (`src/height.rs`, shader `shaders/terrain.slang`, the same function on CPU in f64 and GPU in f32). For a vertex at level V: P = the deepest page level <= V that has a page at that point; heights = Catmull-Rom (C1) of the page samples minus the cluster's `h_ref`, plus zero-mean gradient-noise octaves only for wavelengths finer than the data (`w` from `33 - V` to `32 - P`). Octave amplitude follows the research 05 power law (0.047 m RMS at 1.41 m, exponent 1.07, capped at 256 m), times a slope factor clamp(slope / 0.7, 0.1, 1) (steep ground is rough, the valley floor is smooth). Nothing procedural is added at or above data resolution, so the lidar is reproduced exactly at level 23.
- **Refinement noise and ADR 0009.** The single noise call is `refine_noise` (shader) and `height::refine_noise` (CPU). It is still procgen-core's 2D per-face `gnoise`, which accepted ADR 0009 deprecates for surface fields (it kinks normals by up to 43 degrees across cube edges). The swap to `gnoise3` at the planet-fixed base-surface point is confined to those two functions plus their inputs (an ECEF base-surface offset per vertex and an integer anchor point); it is written up as a note in `terrain-0006`. Vertex inputs are already canonical within a face: every vertex is evaluated from its own integer finest-unit coordinates (face, I, J), so two clusters sharing a vertex pass bit-identical inputs. Across a face edge the same vertex has two (face, I, J) names; that canonicalization is still to do (the AOI is 246 km from the nearest edge). `terrain-face-edge` (`view::face_edge_path`, `terrain-crack-bench --path face-edge`) flies across the face 4 / face 2 edge at 111.72 W: with v2 pages and skirts, 0 crack px.
- **Vertices**: 12 bytes (`terrain-0004`): f32 height relative to `h_ref`; the vertex's normal and its parent-level normal, octahedral 12 + 12 bits each; the parent-level height minus the height as f16, split over the two normal words' top bytes. Positions are rebuilt in the vertex shader from `planet-shape`'s `rel_offset` (normative point 5). Normals come from analytic derivatives of the interpolant and octaves, with tangents through `rel_offset` (point 6).
- **Selection, GPU-driven** (`terrain-0003`; `src/gpu_select.rs`, `shaders/select.slang`, `TerrainGpu::new_gpu_driven` + `prepare_gpu`): S1b's scheme on the real cube-sphere. The GPU walks the quadtree from the 384 pinned level-3 clusters, finds each node's data page through a GPU hash table of resident pages (walking down from the parent's page; the pyramid nests, checked by a test), bounds it from per-page min/max tables (`terrain.page_bounds`, built when a page arrives), builds the bounding sphere from integers with `planet_shape.camera_rel` and the camera cell (`core-coords-0004`), culls against the 4 side planes and the horizon sphere, splits while the cell is larger than 4 px at the sphere's nearest point, and writes the instance list and indirect draw itself. Residency: a parent splits for drawing only if every visible child's cluster is resident, otherwise it draws itself (nearest resident ancestor, never a hole) and its children continue as non-drawable nodes, so the whole missing path is requested in one frame. Requests, page requests and last-used stamps come back through a 4-entry ring of mapped buffers 1 to 3 frames later; the CPU only uploads pages, allocates and evicts slots (child table mirrored by edits) and builds generation jobs. Speed comes from one indirect dispatch per **three** levels: 84 threads per node evaluate all descendants down to three levels below at once, kept only where every ancestor in between splits (a level costs one node evaluation's latency, not its work), and dispatches stop 2 levels below the deepest split level of the latest readback. The CPU reference (`select::select`, f64) applies the same rule (same page walk, bounds, 18-point sphere, 4 planes, `h_ref` quantized to 1/256 m); 2:1 balance is not enforced, it holds by construction on every measured frame (see Metrics). The split rule is still projected cell size, not a screen-space geometric error (point 8). Since `terrain-0004` the distance in that rule is the larger of the distance to the bounding sphere and to the vertical cylinder around the same 18 points (both contain the node): on level 11 data the refinement pad is 240 m, and a camera 150 m above ground sat inside every nearby node's sphere, so everything split to the cap (10^7 nodes, list overflow, holes). GPU and CPU still agree leaf for leaf (`--compare 20`: 555,608 leaves each, 0 mismatches). **Whole globe (`terrain-0010`):** nodes are placed from their face's camera anchor with `lattice_diff` (offset formed by sign, exact up to 2^32 finest units, rounded once to f32) instead of `camera_rel`'s int(I - I0), which wraps beyond 2^31 (half a face, about 4,600 km): the selection used to drop every node out of that reach, so from orbit only a shield-shaped patch around the anchor was drawn. Faces `core-coords-0004` marks not valid (more than about 78 degrees from the nadir) are anchored at their centre vertex by terrain itself (`gpu_select::whole_globe_faces`, through planet-shape's `OffsetAnchor`). Where the old reach held, `lattice_diff` gives the same f32 bit for bit; beyond it the f32 error is a few roundings of the offsets from the anchor (about 5e-7 of them, `core-coords-0004`: a few metres at 10^4 km, unmeasured here; the exact GPU/CPU agreement below bounds its effect), against bounding radii of tens of km for nodes visible from there. GPU and CPU agree exactly from orbit too (`terrain-select-bench --compare 20 --path dive-orbit-to-valley-wgs84`: 59,433 leaves each above 7,000 km, 172,977 over the whole path, 0 mismatches, 0 page-level mismatches; S1 still 555,608 each). The CPU path (`select` + `prepare`) stays for `terrain-bench`, `terrain-render` and `lighting-gi`'s horizon bench.
- **Cracks and pops** (`terrain-0004`, `src/morph.rs`): CDLOD morphing plus skirts. Each vertex stores its height and normal at its own level V and at V - 1 (even vertices: the same function without the finest octave, or the level V - 1 page where V is a data level; odd vertices: the mean of the two even neighbours along the parent triangle's edge or diagonal, matching the index buffer's split). The vertex shader blends by m = clamp((d / D1 - 0.60) / (0.85 - 0.60), 0, 1), d the vertex's distance to the selection camera, D1 the distance at which the parent level's closed-form cell length (at the vertex) projects to the target, so neighbours compute the same m for a shared vertex and morph is a function of the vertex alone. The thresholds satisfy S1 <= min rho and S0 >= 1.03 max rho / 2 over levels 3 to 24 (rho = the selection's cell over the closed form, 0.896 to 1.116; test `morph_margins`): a vertex at the edge to a coarser neighbour is fully morphed and one at a split has not started. Positions move only along up. Skirts stay (32 extra vertices per cluster, 3 cells deep): morph alone leaves gaps where it cannot reach, measured on S1's path at 46 px max and 2.0 px mean per frame without skirts: clusters generated from a coarser page while the finer one loads, parents standing in for missing children, data-coverage and face edges (Catmull-Rom upsampling error, above), and f32 rounding along T-junctions. Cost (L40S, `terrain-select-bench --quick`): generation +13% (p99 0.018 to 0.021 ms), forward draw +11% (landing p50 0.380 to 0.423 ms), vertex pool 127 MB (was 85 MB). Morph is on by default (`TerrainGpu::morph`, `morph_target_px` 4.0, which must equal the selection's target). It is exact only when the morph distance is measured from the camera the clusters were selected for: `prepare_gpu` does that; the CPU path `prepare(cam, clusters)` morphs from `cam`, so a caller that selects for a lagged or widened camera (`apps/stw`) gets the margins above minus the lag, and skirts cover the rest. `TerrainGpu::redraw` takes the projection and selection cameras separately.
- **Rendering**: two passes in `render-core`'s frame graph, `terrain.generate` (compute, one dispatch for all new clusters) and `terrain.draw_forward` (forward Lambert shading: fixed sun, sky ambient, exponential-atmosphere haze; albedo from the albedo pages, grey neutral albedo by slope where they have no land).
- **Albedo** (`terrain-0011`; `tools/albedo_fetch.py` on the pod, `tools/build_albedo.py`, `src/albedo.rs`; output `$STW_DATA/derived/terrain/albedo/v1/`, 3,583 pages, 130 MB). Same page grid as heights, one u16 RGBA sample per cell centre: linear albedo at 630 / 550 / 445 nm (MODIS bands 1, 4, 3) and land coverage alpha; coarser cells are area means of premultiplied children (pyramid check on the written pages: max 0.12% relative, p99 0.03%). Sources: MODIS MCD43A4 v6.1 NBAR via Planetary Computer (public domain), medians of the snow-free 16-day windows centred on DOY 266 and 282 of 2019 to 2023 (NDSI test; snow kept only where every date is snow): levels 6 to 10 global from level 11 cells binned from the /8 overviews (checked to be block means); levels 11 to 14 over 38 to 42 N, 114 to 109.5 W from the full 500 m tiles h09v04 and h09v05 (2019 to 2022; 2023 held out); levels 15 to 18 over the 64 km AOI from ecology-0005's community field: per-community albedo fitted by ridge NNLS to MODIS pixels of natural ground, scaled by a smooth ratio field so each level 14 cell's mean equals MODIS; under NLCD 2021 developed and cultivated land the level 14 target blends from MODIS to the natural model (ADR 0004). This fits satellite reflectance directly, which ecology's principle 5 says far-field appearance should not do in the end: an interim stand-in until near-field generators exist. Drawing: all pages sit in one `Rgba8UnormSrgb` atlas (4,080 x 4,080, 67 MB, uploaded once by `TerrainGpu::upload_albedo`); each cluster carries atlas coordinates for the deepest page level <= V + 2 and <= V + 1, and the fragment shader blends the two bilinear samples with the CDLOD morph factor (pop-free like the geometry). Cost (L40S, whole golden dive, 1080p, exclusive lock, two alternating runs each): terrain group p50 0.192 to 0.226 ms, p99 0.608 to 0.681 ms (+0.07 ms, budget 1.2). This forward pass is a debug stand-in for the visibility buffer and material resolve, which do not exist yet.
- **Seasonal albedo** (`terrain-0016`, ADR 0020 decision 3): `albedo_fetch.py --season june` and `build_albedo.py --season june` build the same pyramid from the 16-day windows centred on day 169 and 177 (10 Jun to 3 Jul) into `$STW_DATA/derived/terrain/albedo/v2-june/` (same 3,583 pages, so atlas size and draw cost are unchanged). The community model is refitted to the June pixels. A cell with no snow-free June date takes the fall value, so the background stays snow-free and keeps land: 729,183 global level 11 cells (southern polar night, southern winter snow) and 29,864 region pixels. `AlbedoStore::SEASONS` lists the sets with their window centre (v1 day 274, v2-june day 173). `Terrain::open_for_day(doy)` loads the nearest set present on disk, and `apps/stw` passes the day of year of `--utc` (or of the `--snow` scene) and prints the set at startup. With no date it uses v1, so the Dive and the December snow scene (day 341, nearer fall) are unchanged. **v3-june** (`terrain-0017`, preferred when present) adds June 30 m reflectance in the AOI. `tools/hls_fetch.py` reads NASA HLS v2.0 (S30 and L30, Planetary Computer `hls2-s30` / `hls2-l30`, public domain). That is surface reflectance with c-factor BRDF normalisation to nadir view (Roy et al. 2016), cloud, shadow and snow removed by Fmask, 10 June to 3 July 2020 to 2022 (Planetary Computer has no 2019 HLS v2), 2023 held out. The median of the clear dates goes onto the level 18 grid of ecology's field v2. `build_albedo.py --season june --field v2 --hls` calibrates it to MODIS NBAR with a per-band gain at fully covered 500 m pixels, uses it directly on natural ground and refits the community model on 33 m cells for developed and cultivated land; level 14 stays forced to MODIS. The pages per community (median NDVI, share with NDVI >= 0.5, median albedo) are in `index.json` `metrics.community_june_hls`, for the stand shaders that must keep this mean. HLS agrees with MODIS at 500 m (median g/r 0.96 vs 0.97), so the June mountains are as green as the satellite data allow. **v4-june** (`terrain-0022`, preferred over v3-june) removes the overpass illumination from the HLS reflectance before it is composited. `tools/hls_topo.py` computes, per granule, the sun position (NOAA equations; azimuth agrees with the granule's `view:sun_azimuth` within 0.05 deg; June overpass sun elevation 65 to 69 deg, zenith 21 to 25), cos i from the lidar v4 level 18 normals, and cast shadow by marching the lidar toward the sun (6 km margin). It fits a C-correction `rho (cos sz + C) / (cos i + C)` per community and band on 2020 to 2022 (pure natural cells, lit), leaves uncorrected the communities whose reflectance does not rise with cos i (Gambel oak 2, greasewood, mesic conifer 7: vegetation density follows aspect there), drops shadowed observations and writes `composite_topo.npz`; `build_albedo.py --hls --topo` uses it. Level 14 is unchanged (rms 0.0001 to v3-june, rule 4). The C table and held-out test are in `index.json` `metrics.topographic_correction`. Not done yet: the fall set v1 has no HLS layer to correct (it is MODIS only, where 500 m averages out most aspect); a fall HLS fetch would be the first step. Known limits of v2-june (experiments.jsonl): the Valley View slopes are only a little green (a* -1.4, vv014 -9.1). The causes are 500 m mixing and the Gambel oak community fitting tan (g/r 0.88) while maple and aspen fit green. Follow-up `terrain-0017`.
- **Feedback without waiting** (`terrain-0014`): the GPU's counters, cluster and page requests and last-used stamp windows go into a ring of 8 mapped readback buffers, consumed as soon as they are mapped. The CPU never blocks on it: if the ring entry it would reuse is still in flight, that frame records no readback. (With 4 entries and the bench's 6 frames in flight, the old blocking wait drained the whole GPU queue every 4th frame: the 16 to 28 ms "residency" spikes of bench-0012.) Readback latency is therefore the GPU's queue depth (about 7 frames in the bench, 3 to 4 in the window), so two things keep convergence fast: page requests are deduplicated on the GPU (a frame-salted stamp table, one request per wanted page per frame; at the summit 90,196 requests per frame became 537, which used to overflow the 2,048-entry list with duplicates), and a readback that reports nodes capped at the dispatch cap makes the next frame dispatch every level once.
- **Paging**: a page pool on the GPU (16,384 slots, 9.2 KB each, 151 MB) with levels <= 9 pinned; per-frame upload budget; a cluster whose page is missing is generated from the deepest resident ancestor page and regenerated when the page arrives (counted as a fallback, never a hole).

Proposals for other layers (not done here, per the stay-inside-your-layer rule):
- `procgen-core`: terrain's layer id is 9 from procgen-core's table (ADR 0015, `procgen-core-0010`; was an ad hoc 3, which the table gives `streaming`).
- `planet-shape` / `core-coords` (from `terrain-0010`, not required by terrain, which now does it in its own shader): `camera_rel` could form the integer offset by sign (`lattice_diff` in `shaders/select.slang`) so it is exact over the whole face instead of within 2^31 finest units, and `CameraCell` could anchor faces it marks not valid at their centre instead of calling them unusable; both are what the core-coords README lists as the missing "orbit altitudes" fallback. Terrain builds its own record for those faces from the published `OffsetAnchor`, so it does not depend on the contents of a not-valid record.
- `data-pipeline`: adopt `tools/build_pages.py`'s page format and datum chain or replace both; the 11 cm step between the 2020 and 2023 lidar is not feathered and the Bingham-style quarry at the Big Cottonwood mouth is not un-humaned.

## What remains unproven

Shown by `terrain-0002/0005`: the cube-sphere mapping on the GPU, real data with a documented datum chain, relative heights at 3,453 m, a first zero-mean refinement below data resolution, paging at 447 m/s with ancestor fallback. Shown by `terrain-0003`: GPU-driven selection within 0.2 ms GPU on S1's path (L40S) with the CPU reference's leaves and 2:1 balance on every compared frame. Shown by `terrain-0004`: morphing between levels (pops 0.0015 to 0.067 px p99 on the Dive paths), a crack-free surface where residency has settled, a continuous surface across a face edge. Shown by `terrain-0010`: the whole globe from orbit (0 crack px above 7,000 km, every ray that hits the ellipsoid shows terrain, GPU and CPU agree leaf for leaf from 10,000 km to the ground). Not yet shown: 0 crack px during residency transients (stale and stand-in clusters), residency converging at 150 m over level 11 data (about 42,000 visible nodes without a cluster on `terrain-face-edge`), the refinement's normals across a face edge (2D face noise), the selection on the reference GPU (4070 SUPER), terrain CPU work within 0.2 ms per frame (residency job building is 0.87 ms p99 at 447 m/s), a screen-space geometric error criterion, crack-free morphing on the 2:1 balanced cut, the 0.7 ms raster target, the consistency contract measured on real nodes, and the pipeline's own pyramid.

## Log

- 2026-12-10: Spec written, M0 to M1 (claude-agent-specs-a). Grounded in S1 measurements (generation about 0.06 ms per frame, drawing 0.8 to 1.1 ms at 4 px, CPU selection 10 to 14 ms) and research 03 data facts. Follow-up tasks `terrain-0002` to `0008`.
- 2026-12-10: Roughness spectrum measured (`terrain-0007`, claude-agent-data): research 05; `terrain/spectrum_slope_err` defined with baselines; best simple refiner so far is a measured class slope with amplitude anchored to the data's own finest octave (not yet run as one method).
- 2026-12-10: `terrain-0002` and `terrain-0005` (claude-agent-terrain): crate `stw-terrain` renders the real Wasatch on the WGS84 cube-sphere from ETOPO 2022, Copernicus GLO-30 and USGS 3DEP 1 m lidar (gallery 260 to 268). `terrain/lidar_rmse_m` valley 0.059 m, bias +0.0003 m (mountains 0.107 m); NAD83-as-WGS84 injection gives +0.56 m bias, caught. `terrain/normal_err_deg` 0.0033 deg at the summit over levels 24 to 31; absolute f32 control up to 8.5 deg at level 32. S1's camera path moved to Twin Peaks (1,100 frames, 447 m/s at 100 m, landing to 2 m): 0 holes; page fallbacks only on the cold first frame (1,648, upload budget 64), none at 447 m/s; generation p99 0.13 ms (upper bound, low clocks). Maturity stays M1: CPU selection (100 to 700 ms per frame at load 50) breaks the frame budget until `terrain-0003`.
- 2026-12-11: `procgen-core-0010` (claude-agent-ids): `height::LAYER_ID` now comes from procgen-core's layer id table, 9 instead of the ad hoc 3 (the table's `streaming`), so the procedural detail octaves below data resolution are re-rolled (same spectrum, different phases). `terrain/lidar_rmse_m` identical (valley 0.0586 m, mountains 0.1066 m; level 23 has no octaves); `terrain/normal_err_deg` 0.0033 deg before and after (0.003326 to 0.003350).

- 2026-12-11: `terrain-0003` (claude-agent-terrain2): GPU-driven selection (`terrain-select-bench`, S1's path at Twin Peaks, 1080p, 4 px, L40S at 2,520 MHz). `perf/terrain_select_ms_p99` 0.130 ms GPU at 447 m/s (0.153 ms over the whole path), 0.035 ms CPU. Leaves against the f64 CPU reference on 100 frames after page residency settles: 2,842,050 vs 2,842,046; 7 nodes decided differently (11 GPU-only and 7 CPU-only leaves), each within 2.1e-5 (relative) of the split threshold or a culling plane, so the difference is f32 rounding at a decision boundary: one level at a node within 2.1e-5 of 4 px, or a node whose bounding sphere reaches into the view (or above the horizon) by less than 2.1e-5 of its radius. 2:1 balance violations 0 on both cuts; holes 0 and overlaps 0 on every compared frame straight after a jump (1.9% of drawn clusters were ancestors standing in); on the path, ancestor fallback 0.9% of drawn clusters p50, 1.7% p99 at 447 m/s. The climb from 0.249 ms is in `experiments.jsonl` (the win: evaluating three levels per dispatch side by side). Open: terrain CPU total 0.92 ms p99 at 447 m/s (residency, not selection); not yet timed on the 4070 SUPER. Gallery 660, 661. Maturity stays M1 until `terrain-0004` and `terrain-0008`.
- 2026-12-11: `terrain-0004` (claude-agent-terrain3): CDLOD morphing (12-byte vertices with parent-level height and normal, S0 0.60 / S1 0.85 from measured margins), skirts kept, `terrain-crack-bench` (cracks against a 50x-skirt reference on a magenta background, pops from the previous frame's clusters drawn from this camera), `terrain-face-edge` path, pages v2 (`tools/reborder_pages.py`: face-edge step 892 m to 0.06 m at level 11), cylinder distance in the split rule (fixes 10^7-node splits 150 m above level 11 data), `terrain-metrics seam`. S1's path: pops 0.190 to 0.067 px p99, gaps without skirts 46.6 to 2.0 px per frame, 0 crack px with skirts; `terrain-face-edge` 0 px. Not met: residency transients 45 to 341 px on stress and valley, and orbit, where most of the globe is culled (pre-existing reach limit). Cost: generation +13%, draw +11% (L40S). Gallery 830 to 834.
- 2026-12-11: `terrain-0010` (claude-agent-terrain4): the whole globe from orbit. Root cause: the GPU-driven selection dropped every node more than 2^31 finest units from its face's camera anchor (`camera_rel` forms int(I - I0)) and every face `core-coords-0004` marks not valid, so from 10,000 km only a shield-shaped patch around the anchor was drawn (about 54,800 of 123,100 globe pixels missing at 960 x 540). Fix in `shaders/select.slang` (`lattice_diff`, reach test removed) and `gpu_select::whole_globe_faces`; no contract change. Coverage test `tests/whole_globe.rs` (frames 0, 600, 1200 of `dive-orbit-to-valley-wgs84` held 60 frames each, as the app's stills): 0 uncovered px (was 54,814, 61,956 and 4,449); 133, 171 and 6 px if the ellipsoid itself is the reference, all inside the limb band where the seafloor lies below the ellipsoid (under 1 px wide). `crack_px_max` above 7,000 km 0 on all three Dive paths (was 522, 524, 520). GPU and CPU agree exactly (0 mismatches over 20 samples each of S1, the Dive orbit and the whole Dive). Cost (L40S at 2,520 MHz, `terrain-select-bench --quick`, exclusive lock, one run each): above 7,000 km selection p99 0.028 to 0.033 ms, forward draw p99 0.029 to 0.066 ms (528 to 2,785 clusters p50: the rest of the globe); S1 stress selection p99 0.1335 to 0.1343 ms, draw unchanged; whole Dive selection p99 0.156 to 0.159 ms. Live app stills along the whole Dive checked by eye (gallery 870): full disc at frames 0, 600, 1200, frames 1800 to 4277 unchanged. Integration note for `apps/stw`: nothing to change; the dark crescent on the far side of the disc from orbit is the app's night side, not missing terrain. Gallery 870, 871.
- 2026-12-11: `terrain-0011` (claude-agent-colour1): measured land albedo. MODIS MCD43A4 NBAR medians (fall 2019 to 2023, Planetary Computer, public domain) for the globe (levels 6 to 10) and the Great Basin around the AOI (11 to 14), ecology-0005 communities with MODIS-fitted albedos forced to the 500 m means for the AOI (15 to 18). Pyramid within 0.12%. Community model held-out RMSE 0.022 / 0.017 / 0.012 (constant 0.043 / 0.034 / 0.024). Drawn through a page atlas with morph-blended levels; terrain group +0.07 ms p99 on the L40S. `apps/stw` feeds the atmosphere the regional mean (ADR 0016 decision 5, 0.07 to 0.12 along the Dive instead of 0.3). Gallery 883 to 885.
- 2026-12-11: `terrain-0016` (claude-agent-colour2): June albedo set v2-june, chosen by world date. Community model held-out RMSE 0.027 / 0.020 / 0.015, against a constant baseline of 0.052 / 0.036 / 0.029. Valley View Wasatch, lower band (L a b): 46.2 +2.8 -2.8 before, 47.2 -1.4 +1.0 after; upper band a* +2.8 to -0.5. At the vv014 viewpoint (5.5 km) the slopes are still a* -2.2 against -9.1 in the photo, so the weak green is in the albedo, not haze. The peak brightness equals June 2012 within 5%, so it is not a snow-year artefact. Dive within 1 code of main. Gallery 1000 to 1002.
- 2026-12-11: `terrain-0017` (claude-agent-colour2): June HLS 30 m albedo in the AOI (v3-june, field v2). HLS confirms MODIS at 500 m (gain 0.97 / 0.98 / 0.88, g/r 0.96 vs 0.97), so a finer source does not make the slopes greener. The Gambel oak fit (g/r 0.90) equals its pure 33 m cells: 72% of the BpS oak 1098 footprint has June NDVI < 0.5; dense oak cells are g/r 1.09, while canopy field spectra are 1.3 to 1.7. Same-binary Valley View lower band L46.5 a-4.1 b-3.2 -> L47.4 a-4.3 b-3.6: structure, not a mean shift. The render loses 11 to 20% of g/r to the unbalanced illuminant (camera-optics). Gallery 1003, 1004.
- 2026-12-11: `terrain-0022` (claude-agent-colour2): topographic correction of the June HLS albedo (v4-june). HLS overpasses in June have the sun at 21 to 25 deg zenith (not 63). C-correction per community and band (SCS+C tried first, reverted: its cos(slope) term keeps a correlation and it over-corrects oak). Held-out 2023: weighted |corr(red, cos i)| 0.087 -> 0.025; barren 0.43 -> 0.06; Olympus barren red in cos i 0.3 to 0.5 0.073 -> 0.177, against 0.185 sunlit, so the west face is no longer 2x too dark in the data. Level 14 unchanged; Valley View band L47.2 -> 47.5, a* unchanged. Gallery 1005.
- 2026-12-11: `terrain-0014` (claude-agent-terrain5): the CPU half of the engine frame. bench-0012's 16 to 28 ms spikes on every 4th frame were not CPU work: `drain` waited (`wait_indefinitely`) on a 4-entry readback ring with 6 frames in flight, so it drained the GPU queue. Ring of 8, never wait (skip the readback when the entry is busy), GPU dedupe of page requests, all levels dispatched after a capped readback. Exclusive `bench full`, RTX 4070 SUPER, desktop in use: `dive-orbit-to-summit` CPU p99 22.4 to 2.1 ms (terrain residency p99 0.24 ms; load 4.8, the first engine run with no invalid reasons), `valley-walk` CPU p99 29.7 to 6.8 ms against 41.7 (load 5 to 10; residency p99 3.2 ms, 1.9 on frames without run-queue wait), GPU unchanged (2.82 / 3.74 ms p99). Determinism hashes equal to the baseline on all three engine paths. Found: at the Valley View the cluster pool is full and about 200 clusters are evicted and regenerated every frame (follow-up task).
- 2026-12-11: `terrain-0019` (claude-agent-terrain5): the owner's live LOD flicker and holes at the Valley View. Three causes, three fixes:
  1. Node bounds below data resolution were padded by the whole refinement amplitude (4.7 m on 1 arc-second data), so centimetre nodes under a 1.7 m eye stayed in the frustum. Nodes at least 4x finer than their data now bound the refinement term itself: coarse octaves at the centre plus a gradient bound (max 2.92 measured, 3.5 used), finer octaves at full amplitude, slope factor from the quadrant slopes. GPU `refine_interval`, CPU twin `select::refinement_interval`, test `node_bounds_contain_refined_surface` (14,400 points inside, closest 1.3 cm). At the standpoint: drawn 97,014 to 73,742, ancestors 4,159 to 0, missing 67,246 to 0, overflow 2 to 0, deepest level 28 to 26.
  2. Eviction saw each slot's stamp only every 8 frames and waited 30 frames against the current frame, so in a fast turn the pool stayed full. Now the whole pool's stamps are read back each frame (512 KB), and slots unused in the last 4 read-back frames are evicted least recently used first, down to 32,768 free. The age counts read-back frames, so the readback lag can never evict a drawn cluster or a drawn ancestor (interior nodes are stamped too). Generation is capped at 4,096 per frame, coarse first (about 1 ms CPU per 1,000 jobs).
  3. The GPU applies selection edits in parallel, so a child pointer cleared by an eviction and set by an allocation in the same frame raced, leaving resident clusters unreachable ("missing" forever). The last edit per entry now wins (CPU dedup).
  Results: in a 240 deg/s turn, max missing went from 171k to 10.9k, and the view recovers to 0 missing about 8 frames after the turn (main never recovered). On valley-walk, missing mean 74,212 to 633, ancestors 6,563 to 190, overflow frames 99.9% to 0.4%. Dive paths: missing p99 593 to 281 (summit) and 453 to 224 (valley). Cost: CPU residency p50 0.06 to 0.20 ms on the summit dive (full stamp merge); valley-walk 1.00 to 0.41 ms. Gallery 964.

- 2026-12-11: `terrain-0018` (claude-agent-lidar1, from claude-agent-terrain5's build): pages **v4** (1 m lidar over the Valley View viewshed, 29 tiles, 7.6 GB) are the default. vv014's camera resected from its skyline (`tools/resect_photo.py`): 40.684627 N 111.797970 W, heading 145.63, pitch 14.64, roll 1.30, 1.85 px RMS; the live engine's skyline vs the photo at that pose 19.4 px RMS on v2, 2.1 px on v4 (gallery 1041, 1044). Owner-view 3x crops, silhouette vs a 5 m lidar DEM at 21:00Z: Olympus 1.32 to 0.81 px, Twin Peaks 1.37 to 0.87, Lone Peak 1.77 to 1.10, Oquirrhs 0.70 to 0.69. Local contrast and shading at 9 to 30 km barely change (+0 to 11%; 4 to 10x below photos): that gap is lighting and materials (lighting-gi-0010, geology-0001). At the vv014 pose (3.8 km) contrast rises 18 to 35% at 1 to 8 px without `--forest`. Gates (L40S): cracks 0 px with skirts, pop p99 0.00269 px (= v2), leaf hashes repeat on all engine paths, orbit_shots_check passes; the dark quadrilateral at frame 1200 is terrain-0012 and appears on v2 too in a multi-shot run.
- 2026-12-11: `terrain-0020` (claude-agent-terrain5): the owner's spin bug in the live path (valley-view-0002's `spin.txt`). Cause: a node is replaced by all four children or none, so a coarse child entering the frustum without a cluster made its parent stand in for four resident subtrees (drawn 43k to 2.3k). Frustum-culled children of splitting nodes are now kept resident (never drawn), and eviction is leaves first. Spin minimum drawn 2,286 to 34,804 or more, 0 frames under 20k (was 27). Stand-in tiles within 50 m of the eye are flattened 0.5 m below it (the startup wall and dark ceiling, gallery/live 1038). The eye ring is implemented but off: +38k resident clusters for near-eye missing 84 to 28 mean. `make_job` is parallel, the generation cap is lifted 4x while the ground near the eye is missing, and there are `near_missing` / `near_fallback` counters. Open: a 74 ms frame at the first spin (corrected by terrain-0021: a 70 ms run-queue wait on the shared pod, not page IO; pages v2 were all in memory), and there are 8 to 13 startup frames with more than 1k missing near the eye (drawn flattened). Gallery 965.
- 2026-12-11: `terrain-0021a` (claude-agent-terrain5): page level files are memory-mapped instead of read whole. With pages v4 (7.8 GB) the eager read took 14 to 58 s at startup on the loaded desktop and peaked at 12.8 GB RSS (the bytes plus a u16 copy); mapped: 0.2 to 1.7 s and 0.79 GB peak RSS for the whole engine (`--stand` Valley View, 24 warm frames). `PageStore::get` is unchanged; samples are byte-equal to the file (test `mapped_samples_match_file`). Samples now load on first touch, from whichever thread touches them: the worker thread and prefetch (terrain-0021) take those reads off the render thread.
- 2026-12-11: `terrain-0021` (claude-agent-terrain5): page reads off the render thread. `loader.rs`: two persistent workers copy a requested page's GPU words out of the mapped file (GPU requests first), and warm the file cache for pages within 8 pages of the eye and of the eye 1 s ahead, at every level; the render thread uploads only loaded pages (the GPU asks again until then). `STW_TERRAIN_SYNC_PAGES=1` restores render-thread reads for A/B, `STW_TERRAIN_PREFETCH_R` sets the radius (0 off). Stats: `majflt` (render-thread major faults), `page_loaded`, `page_pending`, `page_warm_q`, `page_load_max_ms`. Spin on cold v4 pages (file cache dropped, L40S, `--no-near-shadows`): render-thread faults after startup 86 to 7, worst frame with a fault 15.1 to 5.3 ms, worker load latency up to 6.6 ms. No page-IO frame over 10 ms in either mode on NVMe. Near-eye misses over 1k after startup are 0 to 3 frames per run (max 1,335) in every page mode: they are generation-limited spin starts, not pages. With near shadows on, a 45 ms `plan_near` hitch every 15 frames (lighting-gi-0010, also on v2) causes 17 to 29 such frames per run; routed to lighting-gi. Gallery 966.
- 2026-12-12: `terrain-0023` (claude-agent-terrain5): residency in the spin. New per-frame split `res_parts` (drain, page requests, stamps, eviction, events plus sort and allocation, job setup, eviction scans). The spikes were eviction: 16k to 19k slots evicted in one frame after a whole-pool scan and select, 4 to 6 ms. Eviction is now spread over frames (at most twice the last frame's allocations, all that is needed below FREE_LOW / 4), oldest first within 16,384-slot windows of a clock hand (approximate LRU, same age guard and leaves-first rule). Spin, L40S, `--no-near-shadows`, 7 clean runs: residency p99 after startup 5.3 to 5.9 ms to 3.3 to 3.8 ms (target 3 ms not met: the spin needs about 3,500 clusters per frame at about 1 us each), frames over 1k near-eye missing 0 to 3 to 0 or 1 per run (max 1,244). The lead's near-eye-first order and a 2 ms time budget were measured and reverted: order made no difference (near-eye misses during the spin are a steady ~300 either way), and any budget under the spin's demand made both metrics worse. Gallery 2026-12-12/967.
- 2026-12-12: `terrain-0013` (claude-agent-terrain5): un-humaned 2 km disc around the Valley View standpoint, pages `v4n` (env-selected; v4 stays the default until the owner decides). `unhuman_floor.py` v2: landform keep (measured surface at 8 m where it departs from the 152 m trend by 1.5 to 3 m or more, elongated and bending only; not within 100 m of OSM rail, motorway or canal), NLCD 2021 natural-cover protection, disc taper 1,750 to 2,000 m, research 05 valley/fan roughness by regional slope. False positives on the foothill tile with no disc (`unhuman_check.py`): natural shoreline benches, scarps, stream banks 18.5 / 5.5 / 4.1% (v1) to 0.0%. Pages differ only within 2,056 m at L23; rule 4 holds to 0.47 mm (L21 vs mean of L23). Owner view: graded bench and canal cut gone; the standpoint ground is 1.84 m lower. Gallery 2026-12-12/968 to 970.
- 2026-12-12: `terrain-0025` (claude-agent-terrain5): flat facets at 2 cm above the summit block (`dive-orbit-to-summit` 5300, rule 9). The cause was not the level-32 cap or terrain-micro's displacement. Terrain lit `terrain.color` with its smooth vertex normal, while the resolve, terrain-micro and materials rebuilt normals from `vis.depth`. At 2 cm, level-32 faces are about 100 px across and those depth normals differ from the shading normal by up to about 0.1 rad. Fix: new output `terrain.normal` (`Rgb10a2Unorm`, second target of the forward pass; ADR 0028 Proposed). The resolve divides by the shade at that normal, micro tilts its detail onto it, and materials uses it as the base normal. Lattice and dotted seam gone (gallery 971 to 974). Cost, L40S, frames 3400 to 5300 A/B interleaved x3: terrain group +0.013 ms p50; frame +0.013 ms p50/p99 plain, +0.029/+0.024 ms with `--micro --materials` (`Rgba16Float` cost +0.021 ms). Determinism (summit path): drawn repeat true. The blocks' own planar faces and flat colour remain (terrain-micro-0005).
- 2026-12-12: `terrain-0026` (claude-agent-terrain5): per-pixel shading normals from the data pages. Selection walks each drawn cluster's pages on to levels V + 1 and V + 2 (a cluster lies in one page per level up to V + 3), requests and stamps them, and writes their pool slots, corner cells and scales per instance (`terrain.inst_fine`). The fragment shader takes the analytic Catmull-Rom gradient on them and blends V, V + 1 and V + 2 by footprint (cells of 1 px, the larger screen axis; the pyramid levels are area means, so the blend keeps the mean). Measured with `terrain-normals` (new: settles residency at a view, dumps `terrain.normal`) at the Olympus face, Lambert at sun az 250 / el 30, band DoG 1 to 5 px over steep pixels, against a half-fov 1080p reference: kept 0.920 to 0.943 at 1.2 km and 0.961 to 1.008 at 5 km; the mean shade's bright bias at 5 km 3.7% to 2.2%. rock1's 0.35 at L19 is a 1 m map-space band, which a 1080p frame cannot show at 5 km (3.2 m pixels); on screen, vertex normals already kept most of what is visible. Visible gain at vv014 (gallery 983): the face's ribs and ledges. Cost (live, L40S): `terrain` p99 1.11 to 1.26 ms, over the 1.2 ms slice (open). Cracks 0, pops p99 0.024 / 0.0041 px (no regression). Not done: normal variance into roughness (the terrain shader is Lambert and `terrain.normal` has no channel for it); `STW_TERRAIN_FINE_NORMALS=0` and `STW_TERRAIN_FINE_PX` for A/B. A loop over the two pages in `emit_draw` hung the NVIDIA 595 driver (rewritten as a function).
- 2026-12-12: `terrain-0026` (claude-agent-terrain5), per the lead: the per-pixel page reads are replaced by a **normal tile baked at generation** (the albedo atlas pattern). `cs_generate` evaluates the analytic Catmull-Rom gradient of the V + 1 and V + 2 pages on the 33 x 33 level-V + 2 lattice of the cluster and writes it to `terrain.ntiles` (Rgba8Unorm, 128 x 128 tiles, 4,224 px square, 71 MB): rg the V + 1 normal, ba the V + 2 normal, as components along the cluster's tangents (the up component is the rest of the unit length, so bilinear filtering works). The fragment shader does one bilinear fetch and the same footprint blend; `terrain.inst_fine`, the VS tangents and the page reads are gone. Selection still walks to V + 2: a drawn leaf whose cells may exceed 1 px on screen in both directions (`fine_ok`: cell size times the radial incidence plus the node's steepest slope) keeps those pages resident until its tile has them, then asks for an in-place regeneration (slot meta bits 8..9: levels baked; request bits 25..26). Tiles go only to drawn clusters; a full pool takes one from a cluster not visited in the newest read-back frame, else the cluster shades with vertex normals and is not asked again. Zoom metric (same as above): kept 0.954 at 1.2 km (per-pixel 0.943, vertex 0.920) and 1.001 to 1.011 at 5 km (per-pixel 1.008, vertex 0.961), mean bias at 5 km 2.4% (per-pixel 2.2%, vertex 3.7%). Cost (live dive 3400 to 5300 x 2, exclusive lock, L40S, clocks 2475 to 2505 MHz): `terrain` p99 1.136 / 1.145 ms with tiles off to 1.151 / 1.159 with tiles (+0.015 ms; the per-pixel version was 1.26), inside the 1.2 ms slice. vv014: 7.9% of pixels change by more than 4 codes (gallery 986), owner view 0.8%. Cracks 0, pops p99 0.025 / 0.0041 px. Open: **VRAM**: the tile atlas adds 71 MB to cluster pool 127 + page pool 151 + albedo 67 MB, over the 384 MB line; and 16,384 tiles fall short at 5 km (46,762 clusters drawn, about 3,800 tile requests unmet while settling). Rg8 tiles with a V + 1 mip would hold 16k tiles in 40 MB but need rg8unorm storage (`TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES` in render-core). Pitfall: an `RWTexture2D` of rgba8 compiles without `NonReadable`, so wgpu sees read-write storage, which rgba8unorm does not allow; the pipeline was invalid and every frame's GPU work was dropped without an error (selection read zeroed page info: requests with page level 0). `WTexture2D` with `.Store` fixes it.
- 2026-12-12: `terrain-0026` (claude-agent-terrain5), VRAM follow-up per the lead: the tiles are now **Rg8Unorm, rendered** by a raster pass (`terrain.bake_normals`: one quad per generation job with a tile, `vs_bake` / `fs_bake`, atlas loaded, not cleared) instead of written from `cs_generate`. A render target needs no feature flag: rg8unorm storage would need `TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES`, so no ADR. A texel holds the deepest shading level (V + 2, else V + 1). The fragment shader takes V + 2 from one bilinear fetch and V + 1 as the mean of four fetches half a texel around it (a 1-2-1 tent two V + 2 cells wide, the pyramid's area mean), clamped to the tile. The shading frame now comes from the anchor (cube direction and u axis), so `SlotInfo` is back to its old size: tile in `lat.w`, levels in `misc.w`. Atlas 4,224 px square, 16,384 tiles, 35.7 MB (was 71). Zoom metric: kept 0.951 at 1.2 km, 1.010 at 5 km; 5 km bias 1.4% (vertex 3.7%). Live dive, x2, exclusive, L40S, 2475 to 2520 MHz: `terrain` p99 1.124 / 1.131 ms with tiles off, 1.149 / 1.143 with tiles. vv014: 6.6% of pixels change by more than 4 codes (gallery 987). Selection and geometry are unchanged since the crack run above. VRAM: the terrain buffers before this task already total about 435 MB by count (pages 151.5, vertices 127.4, albedo 66.6, slots 23.1, page bounds 21.0, jobs 17.8, edits 8.4, readback 5.6, the rest under 5 each), over the README's 384 MB line. This task adds 35.7 (tiles) + 3.1 (jobs) MB. At 5 km, 16k tiles leave about 3,700 drawn clusters on vertex normals.
- 2026-12-12: terrain-0028 (claude-agent-terrain5): the spin hitch the owner saw.
  - **Cause:** terrain-0026's tile steals cleared the old owner's GPU records with two `write_buffer` calls per steal. A fast turn steals 2,000 to 3,000 tiles a frame, which cost 6.1 to 6.9 ms of CPU.
  - **Fix:** the taking job carries the old slot (`GenJob::fine[0][3]`), and the generation pass clears it on the GPU.
  - **Spin results** (L40S, unpaced): wall p99 went from 17.0 / 17.7 to 12.0 / 14.0 ms, residency max from 14 to 6.5 / 8.1 ms, the same as with tiles off.
  - **At 60 Hz:** the worst frame went from 50 to 33 ms, and frames over 17 ms from 32 to 49 down to 25 / 26.
  - **Images:** Dive stills are identical to main. vv014 differs inside run-to-run variation (tile assignment under a short pool depends on readback timing).
  - **Remaining:** spin residency of 3 to 3.6 ms on hitch frames. See the task file.
- 2026-12-12: terrain-0029 step (a) (claude-agent-terrain5).
  - **Change:** the resident clusters are now a fixed open-addressing table (FxHashMap rehashed in place: 3 to 5 ms frames). Requests are bucketed by level, with a partial select and sort of what the cap lets through, in the same processing order as before. The tile-steal search is bounded.
  - **Spin results** (L40S): part 4 p99 went from 2.4-2.9 to 2.1-2.2 ms, and its run max from 4.8-7.2 to 2.9-3.9 ms. Total residency p99 is unchanged within noise (5.1 to 5.2 ms); it is now set by page uploads, eviction and job setup.
  - **Checks:** missing counts are unchanged; Dive stills are identical (0 px over 4 codes).
- 2026-12-12: terrain-0029 step (b) (claude-agent-terrain5).
  - **Change:** loader pages are uploaded in one staging write plus a copy per page, instead of a `write_buffer` per page (0.9 ms for 256 pages).
  - **Spin results:** part 1 p99 went from 1.7 to 1.3-1.5 ms. Total residency p99 is within noise (4.8 to 5.2 ms).
  - **Checks:** missing counts are unchanged; Dive stills are identical.
  - **Remaining:** full-cap turn frames spend about 4.5 ms across all parts. Reaching the 1.5 ms gate needs residency off the render thread; see the task.
- 2026-12-12: `tools/resect_photo.py` fixes (claude-agent-forest1, from valley-view-0004). (1) The DEM window is read boundless (NaN outside): a box past the DEM's top or left edge used to shift the window and put heights off by hundreds of m (vv009: target 3036 m read as 3364). (2) `--free-focal` residuals are now px at the EXIF focal, and the focal is bounded to 0.8-1.25x: before, shrinking the focal shrank every residual (focal to 0 gave 0 px RMS). Check: vv014 with free focal now gives 1.57 px RMS (0.93 median), focal 0.977x EXIF, heading 145.87, pitch 14.75, roll 1.35 (terrain-0018 fixed focal: 1.85 px, 145.63, 14.64, 1.30).
- 2026-12-12: incidence-aware split (geology-0014, claude-agent-rockrelief, with the lead's go; terrain5 on lighting). From the valley through a long lens (vv001, 10,325 px focal, eye 1.7 m) the isotropic split refined the valley floor seen at grazing incidence to sub-pixel cells on the compressed screen axis and filled the cluster pool: 94k drawn, 14.9k ancestor stand-ins that never resolve (13.9k at `--warm 1500`), and the Olympus and Raymond faces were drawn at level 17 (about 76 m vertices) with their normal tiles never baked (`STW_TERRAIN_FINE_NORMALS=0` changed 0 px). The owner's "blobby mountains" from the valley. The split test now multiplies the projected cell by g = clamp(k c, g_min, 1), with c the node's radial elevation term plus the sine of its unpadded data rise (`rise_data`: the page-bound range over the larger of the node and 5 samples; the padded height range made every deep node look steep, c >= 0.45). Default k = 1, g_min = 0.25; `STW_TERRAIN_INC=k,g_min`, `0` off. CPU twin `select::incidence_factor`, exact against the GPU (`terrain-select-bench --compare 20`, S1 and dive-orbit-to-valley-wgs84: 0 mismatches, 0 holes). L40S, `--warm 400`, shared lock (not timing runs), main to new: vv001 drawn / stand-ins 94.4k / 14.9k to 89.3k / 0, terrain p99 8.9 to 4.4 ms; vv009 93.6k / 3.5k to 22.3k / 0, terrain p50 3.29 to 0.80 ms; owner view 74.2k to 8.2k, terrain p50 1.24 to 0.45 ms (its mountains unchanged within 3% band power: they were not starved); vv014 27.8k to 22.6k (bands within 1%). orbit_shots_check 6/6; Dive stills 3000 to 5300 under 0.05% of pixels over 8 DN. k = 1.5 and 2 still starve vv001. Not done: nodes selected coarser than the distance rule do not morph (m = 0; fallbacks already behave so; skirts cover the boundary); a morph term carrying g, and eviction by screen-space usefulness when the pool is full (vv001 still uses 89k of the pool), are follow-ups.
- 2026-12-12: `terrain-0035` (claude-agent-rock1): July albedo set v5-july. It follows the v5-june recipe (HLS with the topographic C-correction and the lidar un-mix) on 4 to 20 Jul, MODIS windows centred on days 190 and 196.
  - Built on the desktop CPU. HLS 2020 to 2023: 101 training granules and 33 from 2023.
  - The first fetch lost 45 of 134 granules to HTTP errors after about 900 s with 12 workers. A resumed fetch with STW_FETCH_WORKERS=4 completed.
  - HLS against MODIS gain: 0.965 / 0.972 / 0.884 (June 0.952 / 0.964 / 0.867).
  - Topographic held-out |corr| (red, weighted): 0.100 to 0.027 (June 0.087 to 0.025).
  - Level-14 held-out 2023 RMSE: 0.0165 / 0.0136 / 0.0103 (June 0.0201 / 0.0171 / 0.0149). Forcing last fix p99 0.022.
  - A/B in the live engine (L40S, --warm 400, `STW_ALBEDO_DIR`), exposure-matched render/photo on score.py's region:
    - vv001 (5 Jul): Y p5/p50/p95 1.07/1.14/1.03 to 1.05/1.14/1.02. a* is now close to the photo (-1.44 to -0.90 against -0.97). Y_cv 0.72 to 0.74, relief 0.57/0.76 to 0.58/0.80.
    - vv009 (6 Jul, colour down-weighted): p5 0.88 to 0.85. Contrast p95/p5 1.07 to 1.12 and relief 1.10/0.98 to 1.15/1.05 overshoot more.
  - Net: a small improvement on vv001, a small regression in vv009 contrast. Both photo days are nearer the July centre (day 193) than June's (173).
  - The set stays off SEASONS until v5-june is the default. Data: /data/stw and pod /workspace/stw `derived/terrain/albedo/v5-july`.
- 2026-12-12: SEASONS gains v5-june (preferred over v4-june) and v5-july (centre day 193) (claude-agent-rock1). World days 183 to 233 now take July: vv001 (day 186) and vv009 (188) get July, the owner view (177) June. Checks on L40S, --warm 400:
  - Owner view v5-june against v4-june: 1.06% of pixels over 2 DN, 0.40% over 4 DN.
  - vv001 and vv009 scores equal the terrain-0035 July arm.
  - The test covers the 182/183 and 233/234 boundaries.
  - vv009's dark horizontal lines are not in the albedo: v5-june and v5-july are continuous at the spot (L18 cell 4/7871/67467, page edge i 63). Identical reruns put the black wedge slivers at different places or drop them (2 lines, 0 lines, and 1 in the July run), so they are an engine crack that depends on LOD state. Gallery 2010.

- 2026-12-12, terrain-0041. West aerial inspection in `bench/paths/olympus-west.path.toml`. Six-camera log band error for 4, 1.5 and 1 px targets with mean rock exposure and forest off was 0.261, 0.254 and 0.254. Leave defaults alone. Three isolated residual boosts changed measured relief by 0.26 to 0.47 m RMS without recovering the slab faces. Discarded. See `docs/goals/olympus-four-views.md` for the protocol.
- 2026-12-12, terrain-0042. Nine competing plane fits per sample on scratch pages lost local detail (3.809 to 4.085). Incising existing concavities reached 3.777. Neither recovered slab structure. Preserve measured pages.

### 2026-12-12, terrain-0043, page feedback during an orbit

In the Olympus descent and circuit after 22 s, a two-frame collapse of visible rock left trees in front of the wrong slope. A counter probe found 14,552 draws falling to 3,753 with zero missing clusters and zero ancestor fallbacks. Requesting horizon siblings did not help. The elevation cache could discard an active page because its last-use stamp was older than one frame. Each of the 16,384 page slots is sampled once in four frames, followed by asynchronous readback. Keep slots through the sweep and eight-entry readback ring. Minimum adjacent-frame draw retention rose from 26.04% to 98.76% at 720p25. At 1080p100 it was 99.48%, with zero capped or near-missing nodes during the flight. These are L40S pilot results. Additional cache-pressure testing is pending.

### 2026-12-13. Winter contact replay

Grove 80 placed a skirt over the dark patch from 77. Start requesting
one child level before the split on small resident tiles. In 81 the
mean local fallback count after frame 15 fell from 31.83 in the diagnostic
to 0.396. Mean generation rose from 148.75 to 165.70 and maximum resident
count from 63,352 to 68,692. No overflow in that replay. Retest faster
travel and tight page budgets before promotion.

### 2026-12-13. Low camera fallback clearance, terrain-0045

In the grove-123 drift walk, near_fallback was positive on 198 of 420
frames. At 5.5 s and 8 s the eye was 0.330 and 0.421 m from terrain
and 73 and 58 nearby stand-ins were drawn. A constant 0.5 m clearance
would lower level ground on these clusters by 17 and 8 cm, exposing
their neighbors' skirts. All stand-ins now share a clearance plane
six near-plane distances below the selection camera, capped at 0.5 m.
At 0.30 m this gives 9 cm of clearance. At 1.70 m the original plane
is unchanged. This does not change selection, requests, heights stored
in the mesh, or skirt depths. The regression test covers 2 cm to 100 m.
Retest with the moving camera, since held frames settle and lose the
transient stand-ins.

### 2026-12-13. Low winter eye and local displacement

ADR 0062 adds terrain.snow_bed, a 512 square RGBA16F texture addressed
by two camera-relative mapping rows. The snow layer writes signed local
height in metres before terrain drawing. Inactive views leave the rows
zero. Terrain uses the red channel and fades the offset out from 4 to 6 m.
The measured DEM and CPU collision surface remain unchanged. Coarse
fallback tiles retain the 0.50 m safety cap. Detailed stand-ins only apply
the near clearance within 2 m. Compare 123 at 5.5 s with 140. The sampled
640 by 360 S1 crack check (144, every 60 frames) reported zero uncovered
pixels on both strict and standard counts.

### 2026-12-13, rapid climb (ADR 0067 proposed)
Cluster requests can name an older, coarser page after finer data arrives. On generation follow resident children to the vertex grid, stopping at the first gap. Flight 32 showed airborne tiles at 1.7 s. Synchronous loading in 33 did not fix it. The same view was clear in 34 and 35. Performance gate pending.

### 2026-12-14, world flight (terrain-0046, proposed ADR 0080)

The desktop Fly path outside Utah can now prepare regional page sets with
`tools/flight.py` before starting the unchanged engine. At launch, height
spacing goes from about 4.5 km to 35 m on L18 where GLO-30 is available.
Colour goes from about 9 km to 10 m on A20 with an optional 2 m contrast
inset on A22. Cells are nominal and latitude dependent. Roads and roofs
are still part of a surface. Encoding individual building heights as
terrain produced spires and was rejected.

[Measurements and data credits](../../docs/research/world-flight.md).
The Alps flight had a wall p99 of 11.002 ms on L40S at 1080p. The Dive
gate remains open. No change to the default terrain, maturity or budget.

### 2026-12-14, mountain scale (terrain-0046, proposed ADR 0080)

The v10 flight cache keeps GLO-30 at L19 near launch and full GLO-90 to
L17 across the distant patch. Optional US 3DEP uses L20 with GEOID18.
Distant Alps p95 error against 22,207 GLO-90 posts fell from 46.651 m to
8.149 m. These numbers measure page resampling. Heights have no gain.
Selected alpine views use separate Sentinel green and SWIR data in colour
gaps. See [methods and caveats](../../docs/research/world-flight.md).
L40S 1080p wall p99 was 9.987 ms at Khumbu and 11.002 ms in the Alps.
The reference gate remains open.
### 2026-12-19, terrain-0047, opt-in Olympus joint study

[Study, reproduction and metrics](../../docs/research/olympus-joints.md) ·
[Landscape goal](../../docs/goals/landscape-continuity.md).
The page tools add generated L24 and L25 to a separate v4-based directory.
L25 changes 3.75 cm RMS against smooth subdivision. Worst area-weighted
parent error across both levels is 1.002 mm. The rim fit reduced maximum
data-term mismatch from 599 mm to 0.655 mm. Local CPU shadow changes at
5° cover 1.061% of L25 samples. Test the procedural term across the rim
and compare live motion before promotion. No default or maturity change.

### 2026-12-19, terrain-0047, Earth-inspired regeneration

[Live comparisons](../../gallery/2026-12-19/index.md) and
[replay](../../docs/research/olympus-joints.md#regenerating-the-mountain).
Regenerate steep terrain on the west face with tilted beds, fracture
retreat and local thermal erosion. PageStore accepts an optional per-level
overlay of complete existing pages in a private mapping. The experiment
uses L17 to L23 overlays and two finer levels. No default or maturity change.

| Study metric | Joint control | With rockfall |
|---|---:|---:|
| Max L25 rim error, mm | 0.535 | 0.886 |
| L25 local shadow at 5° | 38.83% | 41.06% |

Nine Python and 16 Rust terrain tests passed. L40S live captures confirm
L25 selection. Gaps in motion and streaks on cliffs remain. Both generic
quick timings were invalid. The reference budget and realism are open.

### 2026-12-19, terrain-0047 close approach

[Last metres](../../docs/research/olympus-joints.md#last-metres-l26-and-moving-gaps).
The optional Olympus study now cuts interrupted joints at L26 and rebuilds
coarser levels. On the v4n patch the L26 decoded parent error peaked at
0.777 mm. Ten Python tests passed. No change to default selection.

| L40S wall flight, 1,801 moving frames at 01:40 UTC | Off | Preload near splits at 90% |
|---|---:|---:|
| Frames with nearby fallback | 197 | 0 |
| Mean generated clusters per frame | 55.54 | 58.12 |
| Frames with evictions | 0 | 0 |

The 00:55 UTC [close flight](../../gallery/2026-12-19/index.md) still had
18 of 1,201 frames with stale nearby draws. A speculative refresh stalled
during startup and was removed. Quick timing was invalid on the L40S.

[Block placement](../../docs/research/olympus-joints.md#shelf-placement).
At bdbc94bb the count of L26 samples over 40 cm above all four samples
four cells away fell from 28 to zero. The L26 parent mismatch stayed
at 0.777 mm. Eleven Python tests passed. Cold loading still failed on
18 of 401 frames in the shelf flight, all within the first 0.52 s.

### 2026-12-19, terrain-0047 Valley View

[Millcreek comparison](../../docs/research/olympus-joints.md#return-to-millcreek).
The separate valley generator tests L21 ribs and cuts, preserving the
finer measured relief and rebuilding coarse offsets. On Olympus at
strength 0.64, the ratio of direct-light contrast to original direct
light was 1.205 at vv014 and 1.150 at vv001. The corresponding ratios
in the photos versus archived captures were 1.206 and 1.150. Both
views informed the fit. Adding the finer band exposed excessive contrast
on the west face. Filtering the added relief at 0.90 reduced the two-band
fit error from 0.0830 to 0.0514. No current render or timing claim. Fifteen
Python tests passed. Defaults and maturity unchanged.

### 2026-12-19, terrain-0047 live valley test

[Live frames](../../gallery/2026-12-19/index.md) and
[scorecard](../../docs/research/olympus-joints.md#live-valley-comparisons-on-the-rtx-4070-super).
The opt-in `--front` squares include 66.85% of sampled high terrain in
the owner's Millcreek view (29.98% before). At 1.30 with cuts, Olympus
16 to 64 px contrast went from 0.2528 to 0.2898 against 0.2981 in
the photo. West Jordan correlation dropped from 0.2356 to 0.1998.
No default change. Sixteen Python tests passed. Five sampled patches
across three overlays had at most 4.752 mm shared edge and 3.651 mm
parent delta error. No budget claim.

### 2026-12-24, slope cover (ADR 0104, Proposed)

Slopes over about 14 degrees get grass, brush, soil and stone chutes from the measured greenness, aspect
and a drainage window computed from the height pages, in the pass `terrain.slope_cover`. RTX 4090, indicative: 0.23 to
0.28 ms for the pass, `draw_forward` unchanged within 0.03 ms (inside the forward pass it cost 1.2 to 1.8 ms). Three
blind same-pose comparisons against the base went to the new one, but with the drainage window 21 km off (geodetic against
geocentric latitude), so without drainage near the camera. With the fix: one of one at vv014, "modestly", with the middle
slopes named as worse: too pale and bare. That was rock drawn over brush: over geology 61c59db3 the four slope boxes are 16.2 levels
off the photo on average (base 18.2, before that commit 27.7). Not proven: motion, the mean colour with distance,
exclusive timing. `STW_SLOPE_COVER=0` turns the cover off, `bench/slope_views.sh` renders the views.
**The first version (9b568c3a) was pulled out of the terrain train.** At vv009 it broke closed forest into orange shreds.
Same build, box (1530 to 1680, 60 to 190): warm pixels 3 % with the cover off, 15 % on, photo 0. The far stand reads its
tree cover from the pixel's terrain colour, so every bright streak of straw or soil deleted trees. Now the cover is a
ratio around the measured colour, closed where the measurement is dark, and fades between 0.9 and 3 m per pixel: 3 % warm,
the same as with the cover off (on the base of 0b4e29da: fine contrast 10.7 both, photo 6.2). Lesson: a layer that changes the terrain colour changes the
far forest, so check vv009 and vv001 with every colour change. After changing thresholds in `slope_cover.slang`, refit
its mean with `tools/slope_cover_mean.py`. Against that base the gains are near (ground between rocks, `olympus-air` and 120 m up);
at vv014 the four boxes are even (15.1 against 15.3 levels off the photo).
**vv009's right slope was brown because of the colour conversion** (2026-12-25). One build with a switch, cover off, box
(1300,60) to (1780,270), pixels redder than green: photo 0.1 %, base 1.5 %, everything on 8.6 %, conversion off 1.0 %, the
base's `rock_unmix` alone 7.6 %. `bands_to_rgb` is right for spectra; the likely reason is that the far stand pins crowns plus ground to the hue of
the 30 m cell from above, and a slope from the side shows mostly crowns. The pages are drawn in bands again (ADR 0104
says when the conversion can return). `rock_unmix` keeps the measured mean in every channel now.

### 2026-12-24, terrain-0038, measured land around the Dive (orbit lane)

Cause of the smear and of the flat blue square over Colorado: missing data, not shading. Outside
39 to 42 N, 113 to 110 W the heights stopped at level 11 (3 km) and the albedo at level 10 (6 km);
where a page had neither coverage nor height above the geoid it drew the ocean stand-in.

- **Heights v6** (`tools/wide_build.py heights`, then `reborder_pages.py --levels 6-16`): v4 with
  Copernicus GLO-30 at levels 12 to 16. Level 16 (132 m) over 38.9 to 42.4 N, 114.1 to 109.3 W;
  level 14 over 36 to 45.6 N, 118.6 to 104 W; level 13 over 32.4 to 48.6 N, 123.6 to 101 W. Levels
  17 to 23 are v4's files.
- **Albedo v6-fall, v6-june, v6-july**: MODIS 500 m to level 13; Sentinel-2 at 160 m for levels 14
  to 16, with the overpass sun's shading removed. MODIS sets the colour at 6 km and up. Levels 17
  and 18 are v1's, v5-june's and v5-july's files.
- **No built world**: WorldCover's cropland and built-up cells take the colour of flat, dry, natural
  ground around them. The first build printed Provo's blocks and the Bear River farms from 50 km.
  Reservoirs are still in the measured albedo (open).
- The new pages are scaled to the kept level 17 pages' broad colour where they meet, over about 5 km.
- Sources: Copernicus DEM GLO-30 (free licence, credit DLR and Airbus, provided under Copernicus by the
  EU and ESA), Sentinel-2 L2A (Copernicus open data), MODIS MCD43A4 v6.1 (NASA LP DAAC, public domain),
  ESA WorldCover 2021 v200 (CC BY 4.0).
- Rebuild, from `layers/terrain/tools` with numpy, scipy, rasterio, pyproj, requests, h5py and pillow, the
  EGM2008 2.5 minute grid (`us_nga_egm08_25.tif`) in `$STW_DATA/proj`, `D=/dev/shm/orbit` and
  `T=$STW_DATA/derived/terrain`: `wide_fetch.py dem`, `cover`, then `modis` and `s2` each with
  `--season fall` and `--season june` (about 1 GB, 10 minutes); `wide_build.py heights --base $T/v4 --out
  $D/v6raw`; `reborder_pages.py $D/v6raw $D/v6 --levels 6-16`; `wide_build.py albedo --season fall --base
  $T/albedo/v1 --out $D/v6-fall`; the same with `--season june` for `v5-june` to `v6-june` and `v5-july`
  to `v6-july` (5 to 10 minutes each).
- Install on a machine (tested on pod 3 in a separate folder, 9 s; it checks `tools/v6.sha256` and never
  touches a folder that exists):
  `layers/terrain/tools/install_v6.sh SRC $STW_DATA/derived/terrain`, where SRC holds `v6`, `v6-fall`,
  `v6-june` and `v6-july`. The desktop copy is `/home/roman/stw-swarm-keep/orbit`; copy it to a pod
  with `rsync -a --no-links --include='/v6/***' --include='/v6-*/***' --exclude='*'`.
  In the installed `v6`, levels 17 to 23 and `checkpoints.bin` are links to `../v4`.
- With terrain-a's cliffs: give the folder of the build named in `tools/rock1.sha256` as a third argument.
  That adds `v6-rock1`, which the engine takes only through `STW_TERRAIN_PAGES` while ADR 0092 is Proposed.
  Do not run `wide_build.py heights --base ROCK1` for this: it ignores the overlays that hold rock1's
  changes and writes an index naming files it does not make.
- When a set that the build prefers is missing or cut short, the engine prints one line,
  `stw: WARNING: terrain pages PATH: ...; using the older PATH`, and `bench/swarm_set.sh` repeats it.
- Forcing each 500 m cell to MODIS was tried first and dropped: MODIS's gridding blurs over 1 to 2 km
  and that blur replaced the detail.
- The sea stand-in has open-water colour and a Cox-Munk sun glint with a planet-fixed wind field
  (`sea_glint`). It is a stopgap until ocean-0009 puts the ocean in `water.surface`.
- Open: rows of bright dots at 1,761 km where only level 11 exists (also in v4; not the lakes and not
  `light.sun_vis`). Not timed; the albedo atlas grows from 3,583 to about 12,000 tiles.

### 2026-12-24, terrain-0047 joint-block cliffs

[ADR 0092](../../docs/decisions/0092-joint-block-cliffs.md). `tools/wasatch_rock.py`
rebuilds the bedrock of Olympus, Twin Peaks and Lone Peak as stacks of joint blocks, down to
L24 (0.5 m cells). Blind reviewers preferred it to the survey terrain at vv014 (narrowly),
olympus-air (moderately) and Twin Peaks from the west (by a hair). At L21 to L23, shared edges
agree within 12.1 mm and parents within 5.7 mm. A second build added ledges
(`--ledges`) and limited cliffs to measured bare rock (`--rock-field`). It won by a hair at Twin
Peaks (fewer cracks on soil) but lost narrowly at vv014 (shallower clefts), so both stay options. The page set had no measurable pass cost at
olympus-air (L40S, shared runs, indicative).

Pages are data, so they are not in git. Build them from the v4 survey pages, about 360 MB on
top of v4 and a few minutes on 12 threads. The app uses `derived/terrain/rock1` when it exists:

    NUMBA_NUM_THREADS=12 python -B layers/terrain/tools/wasatch_rock.py \
        $STW_DATA/derived/terrain/v4 $STW_DATA/derived/terrain/rock1

Check with `sha256sum -c` against `tools/rock1.sha256` in the page directory. A build on another
machine may differ, because joints pass through floating-point noise. `--preview --window face` writes grey CPU stills in about a minute, for exploring.

The near sun march now plans up to 7 page levels and 40 steps, so at vv014 it reaches L23
instead of L22. `lighting.sun` p50 at vv014 went from 0.53 to 0.65 ms (L40S, shared runs,
indicative). On survey terrain alone a blind reviewer called that change a tie.

Still wrong: ribs run parallel down the fall line, cross ledges are weak from the valley, a few
cracks still land on steep soil, and there is no talus at the foot of the walls.

### 2026-12-25, published frame textures (doc-core, docs only)

`gpu::NORMAL` and `gpu::SNOW_BED` are now under Outputs, with encoding, users and what may not change (hard rule 6). The alpha of `terrain.normal` was given as always 1 on the ground; loose stones have carried 2/3 there since ADR 0112, and geology depends on it.
- 2026-12-25: `Terrain::elevation_at` and `elevation_at_key`: the height of `height_at` to the bit without its normal, 182 ns instead of 435. Use it where the normal is not needed.
