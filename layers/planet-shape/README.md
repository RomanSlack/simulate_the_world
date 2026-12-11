# Layer: Planet shape (`planet-shape`)

**Maturity:** M1 (Specced)
**Bands:** B0-B1 (visible as the planet's shape); its mapping functions are used under every finer band
**Depends on:** `core-coords` (ECEF types, anchors), `procgen-core` (`CellKey`, face orientation table)
**Depended on by:** `terrain`, `ocean`, `water-lakes`, `atmosphere`, `clouds`, `celestial` (geodetic position of the observer), `streaming`, `data-pipeline` (tile geometry), `flight-camera`, `bench`

## Purpose

`planet-shape` is the shape of the Earth with no terrain on it: the **WGS84 ellipsoid**, the **EGM2008 geoid** (where sea level is), and the **cube-sphere tiling geometry** (where a `CellKey` is on the ellipsoid, how big it is, its local frame, its bounds). It also provides the cancellation-free functions the GPU uses to place vertices relative to an anchor on a curved surface.

It is **not** responsible for: elevations (`terrain`), water surfaces (`ocean`, `water-lakes`, which take sea level from here), key topology (`procgen-core`), the precision plumbing and camera (`core-coords`), or transforming source datums such as NAD83/NAVD88 (`data-pipeline`, using PROJ).

## What reality looks like

- **The ellipsoid.** WGS84: a = 6,378,137 m, 1/f = 298.257223563, b = 6,356,752.314 m, so the polar radius is 21,385 m shorter than the equatorial (computed). At Twin Peaks (40.6 N) the geocentric radius is 6,369,124 m, 1.9 km less than the 6,371 km sphere S0 used, and geodetic latitude exceeds geocentric latitude by 0.190 degrees (maximum 0.192 degrees at 45 degrees; computed). Treating geodetic coordinates as positions on a sphere would misplace the Salt Lake Valley by about 21 km north-south.
- **Up is not radial.** Ellipsoidal heights are measured along the ellipsoid normal. Displacing a 3,453 m summit radially instead of along the normal moves it 11.5 m horizontally (computed). S1 displaced along a flat z axis, so it never met this.
- **Visible from orbit.** From 10^7 m above the surface the Earth's disc spans 45.8 degrees of the 60 degree view; flattening changes the limb radius by about 1.5 px (computed). Small, but measurable, and a sphere would fail a limb test.
- **Curvature.** Drop below the tangent plane is d^2 / 2R: 0.078 m at 1 km, 7.8 m at 10 km, 785 m at 100 km (computed). Invisible at B3 and B4, dominant in B1.
- **The geoid.** EGM2008 undulation ranges from **-106.9 m** (4.7 N, 78.75 E, south of India) to **+85.8 m** (8.4 S, 147.4 E, New Guinea) on the 2.5' grid (`planet-shape-0005`). In the Salt Lake Valley it is **-16.06 m at Twin Peaks** (40.5958 N, 111.7311 W) and **-17.09 m on the Great Salt Lake** (41.1 N, 112.5 W), both from our CPU function and GeographicLib GeoidEval to 1 mm; S4 found -16.8 to -15.8 m over its 1 x 1 degree tile. Copernicus GLO-30 heights are EGM2008 orthometric; UGRC and 3DEP lidar are NAVD88 with GEOID12B or GEOID18 ([research 03 §1, §5](../../docs/research/03-earth-data-salt-lake-valley.md)). The ocean surface must be the geoid, not the ellipsoid: a 100 m error would flood or drain kilometres of coastal plain.
- **Cube-sphere projections.** Ratio of largest to smallest cell, area / edge length: linear 5.18 / 2.12, tangent 1.412 / 1.414 (computed at 512 x 512 cells per face, not re-measured). **Quadratic (S2 default), measured over all 6.3 M cells at level 10 (`planet-shape-0003`): 2.0917 / 1.807 on the unit sphere, 2.115 / 1.822 on WGS84 with the geodetic-normal mapping.** S2's own exact cell areas (s2sphere `Cell.exact_area`) give 2.0917 at level 10, and S2's metrics give 2.0968 as the limit for deep levels (`kMaxArea / kMinArea`); the earlier figure of 2.087 was an under-estimate. The ellipsoid adds about 1.1% because polar cells cover more ground per steradian of normal (area element 1/K = M N, which is (a/b)^4 = 1.0135 times larger at the poles than at the equator). The smallest cells are at the middle of face edges, the largest near the face diagonals at about s = 0.3 and 0.7 (gallery 96). Cell axes meet at 59.8 to 120.2 degrees (corner cells).
- **Where The Dive is on the cube** (S2 face numbering; measured by `planet-shape-report`, `planet-shape-0003`, at spike S0's Twin Peaks point 40.5958 N, 111.7311 W). Twin Peaks is on face 4 (the -Y face) at **(u, v) = (-0.9225, -0.3986)** (the M1 text had (-0.399, 0.923), swapped and with a sign error), i.e. (s, t) = (0.031, 0.268), near the face's u = -1 edge. That edge is the face 4 / face 2 boundary: it crosses this meridian at 42.890 N, **254.8 km** north along the meridian, and its nearest point is **246.0 km** away at 42.73 N, 112.52 W (WGS84 geodesic via pyproj; the M1 text said 233 km). The face 4 / face 3 edge is 2,122 km away (nearest at the cube corner, 35.26 N, 135 W). A level-24 cell at Twin Peaks is **0.526 m (along s) x 0.509 m (along t)** with its axes **104.5 degrees** apart (a parallelogram with 75.5 degree corners, 14.5 degrees of shear); level 32: 2.05 x 1.99 mm. The valley itself is clear of face edges; the orbit-to-valley flight may cross the face 4 / face 2 edge.

## Representation per scale band

| Band | Representation | Source | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Analytic WGS84 ellipsoid under a cube-sphere quadtree (levels about 8 to 13). Terrain relief is at most 0.83 px from 10^7 m (8,848 m x 935 px/rad / 10^7 m; computed), so the silhouette is the ellipsoid. Geoid on a coarse GPU grid for the ocean surface. | Analytic WGS84, EGM2008 grid | Same quadtree; nodes split by `terrain`'s screen-space error |
| B1 (200 to 10 km) | Same mapping at levels about 13 to 18. Curvature dominates the horizon (785 m drop at 100 km). Geoid sets sea level for coasts and the ocean. | Same | **B1 to B2:** nothing visible changes. `planet-shape` stops being a distinct visual element and continues only as the mapping under `terrain` at every finer level (keys to positions, normals, frames). There is no representation switch to blend. |

## Mapping (normative)

1. **Faces and projection.** Face numbering, face axes and (i, j) orientation follow S2 (shared table with `procgen-core`). For a point at finest-unit coordinates (face, I, J): s = I / 2^32, t = J / 2^32; u = quadratic(s), v = quadratic(t) (S2's st-to-uv); cube point c = S2 face frame applied to (1, u, v); direction n = c / |c|.
2. **The direction is the geodetic normal.** n is interpreted as the ellipsoid normal, not as a geocentric direction. The surface point is `P(n) = a (n.x, n.y, (1 - e^2) n.z) / sqrt(1 - e^2 n.z^2)` and a point at ellipsoidal height h is `P(n) + h n`. Consequences: geodetic latitude = asin(n.z) and longitude = atan2(n.y, n.x) exactly; tile heights are ellipsoidal along the true normal; no radial-displacement error. When the pipeline uses S2 libraries, it must read S2's latitude and longitude as **geodetic**, never convert geodetic to geocentric first; then both sides agree exactly.
3. **Cancellation-free relative positions on the GPU.** The GPU never forms an absolute ECEF position in f32 (0.5 m spacing). Given an anchor (its cube point c0, normal n0, finest-unit origin (I0, J0), reference height h_ref) and a vertex at integer offset (dI, dJ) plus an f32 sub-unit offset and a relative height h_rel = h - h_ref, it computes `P(n) + h n - (P(n0) + h_ref n0)` only from small quantities: dc from the integer offset and the difference of quadratics (4/3)(s - s0)(s + s0); dn = dc / |c| + c0 (1/|c| - 1/|c0|) with `1/|c| - 1/|c0| = -(2 c0.dc + dc.dc) / (|c| |c0| (|c| + |c0|))`; the same pattern for the ellipsoid factor; then `h_rel n + h_ref dn`. Error target: at most 0.01 px at every distance (core-coords guarantee). **Measured (`planet-shape-0004`): worst 9e-6 px at the draw distance of every level 0 to 29, relative error at most 4.8e-7 of the offset at every size, face-edge seams 7e-6 px.** No series expansion is needed: with x = s - 1/2, S2's quadratic is u = (4/3) x (1 + |x|), so du = (4/3) dx (1 + |x| + |x0|) on one side of the face midline and (4/3)(dx + x|x| - x0|x0|) across it, both free of cancellation; the ellipsoid factor uses the same difference-of-square-roots pattern as 1/|c| (`src/offset.rs`).
4. **Bounds.** For a key and a height range [h_min, h_max] (from `terrain`), a bounding sphere and an ellipsoid horizon-culling test (Cesium-style), in f64 on the CPU and in camera-cell-relative f32 on the GPU.
5. **Geoid.** `N(lat, lon)` from EGM2008. CPU: 2.5 arc-minute grid (37.3 M posts, 74.7 MB as u16 with GeographicLib's encoding N = -108 m + 0.003 m x value, so quantization is at most 1.5 mm; int16 centimetres would have spent half of the 1 cm budget on rounding), bicubic (Catmull-Rom). GPU: **5 arc-minute grid (the 2.5' posts subsampled by 2; 18.7 MB as `R16Uint`), bicubic**, chosen by measurement: over the ocean its worst error against the CPU is 0.059 m (p99 0.012 m); 5' bilinear reaches 0.23 m and the 15' grid 0.94 m (bicubic) to 1.48 m (bilinear), with errors along trenches, ridges and seamounts (gallery 161). Orthometric height H = h - N.
6. **Local frames.** East-north-up basis at any normal, in f64, used by `core-coords` anchors.

## Inputs

- EGM2008 geoid grids, via `data-pipeline` (STAC catalog entry, stored under `$STW_DATA`, never in git).
- `procgen-core`: `CellKey`, face orientation table, canonicalization at edges.
- `core-coords`: ECEF type, `Anchor`, `CameraState`.
- From `terrain` at runtime: per-node height range for bounds (passed in by the caller, not read from terrain's internals).

## Outputs (contract)

Rust crate `stw-planet-shape` plus a shader module:

```text
const WGS84: Ellipsoid { a: 6378137.0, inv_f: 298.257223563, b, e2 }
fn geodetic_to_ecef(lat: f64, lon: f64, h: f64) -> DVec3
fn ecef_to_geodetic(p: DVec3) -> (f64, f64, f64)               // round trip <= 1 µm, h from -11 km to +10^8 m
fn quadratic_st_to_uv(s: f64) -> f64;  fn quadratic_uv_to_st(u: f64) -> f64
fn finest_to_normal(face: u8, I: u64, J: u64) -> DVec3            // vertex-exact, I, J in [0, 2^32]
fn key_center_normal(k: CellKey) -> DVec3
fn key_point(k: CellKey, h: f64) -> DVec3                          // ECEF of the cell centre at height h
fn normal_to_key(n: DVec3, level: u8) -> (CellKey, frac: DVec2)
fn enu_basis(n: DVec3) -> DMat3
fn cell_metrics(k: CellKey) -> (edge_s_m: f64, edge_t_m: f64, axis_angle_rad: f64)
fn bounds(k: CellKey, h_min: f64, h_max: f64) -> BoundingSphere
fn horizon_visible(cam: &CameraState, b: &BoundingSphere) -> bool
fn geoid_n(lat: f64, lon: f64) -> f64                            // radians in, metres, EGM2008 2.5' bicubic
fn to_orthometric(h: f64, lat: f64, lon: f64) -> f64
struct geoid::GeoidGrid { width, height, offset, scale, data: Vec<u16> }   // load_pgm, subsample, n_bilinear, n_bicubic (degrees)

// shader module (Slang, shaders/planet_shape.slang)
struct AnchorGpu { m: [vec4<f32>; 3] /* basis^T F */, xy0: vec4<f32> /* x0, y0, u0, v0 */, zrow: vec4<f32> /* ECEF z in face axes, z0 */,
                   misc: vec4<f32> /* |c0|, h_ref, sqrt(1 - e^2 z0^2) */, ij: vec4<u32> /* I0, J0, face */ }   // 112 bytes, built in f64 by OffsetAnchor::gpu
fn rel_offset(a: AnchorGpu, dI: i32, dJ: i32, sub: vec2<f32>, h_rel: f32) -> vec3<f32>   // metres, anchor basis
struct GeoidGpu { dims: vec4<u32> /* width, height, mode, 0 */, params: vec4<f32> /* offset, scale, posts per degree, 0 */ }
fn geoid_n_gpu(grid: texture_2d<u32> /* R16Uint, 5' */, g: GeoidGpu, n: vec3<f32>) -> f32   // metres
```

Guarantees: f64 functions agree with an exact reference within 1 µm (measured against 60-digit mpmath; GeographicLib's C++ `Geocentric` is not installed here, and PROJ's `cart` inverse is not accurate enough to serve: 1 µm is exceeded above about 10 km of height, 0.19 m at 10^7 m); `rel_offset` meets the 0.01 px guarantee of `core-coords` for every node level 0 to 29 and every distance; all functions are defined at face edges and corners. Vertex positions need **no** canonicalization: `finest_to_normal` is bit-identical for a shared edge or corner vertex reached from any face (tested on all 12 edges and 8 corners); canonicalization matters only for hashing, which is `procgen-core`'s.

**Implemented (`planet-shape-0002`, `0003`):** `Ellipsoid`, `WGS84`, `geodetic_to_ecef`, `ecef_to_geodetic` (Vermeille closed form in Karney's arrangement, non-iterative, total including the centre), `enu_basis`, `normal_from_geodetic`, `geodetic_from_normal`, `surface_from_normal` / `point_from_normal` (Mapping point 2), `quadratic_st_to_uv`, `quadratic_uv_to_st`, `finest_to_uv`, `finest_to_normal`, `st_to_normal`, `key_center_normal`, `key_point`, `normal_to_key` (returns the in-cell fraction too), `cell_metrics`, `bounds` (17 x 17 samples at both heights, padded by the longest sub-quad diagonal plus sagitta; at most 30% looser than the true radius in tests). `CellKey` is a field-for-field local mirror of `procgen-core`'s until `stw-procgen-core` lands. **Implemented (`planet-shape-0004`):** Slang module `shaders/planet_shape.slang` with `AnchorGpu` and `rel_offset`; `offset::OffsetAnchor` (builds the GPU record), `offset::rel_offset_f64` (truth by the same algebra in f64, within 5.4e-16 relative of a 60-digit mpmath reference, fixture `tests/fixtures/rel_offset.csv`), `offset::rel_offset_emulated` (CPU f32 emulation), `offset::rel_offset_naive_f32` (negative control), `gpu::RelOffsetProbe` (compute readback). Contract changes, with reasons: `AnchorGpu` carries precomputed constants (`x0 = s0 - 1/2`, `|c0|`, `sqrt(1 - e^2 z0^2)`, and `M = basis^T F` so the result lands in the anchor basis with one matrix) instead of `c0`, `n0`, `basis`; the anchor must be a finest vertex with I0, J0 < 2^32. Offsets are i32: the far edge of a level-0 node from its centre (+2^31) is passed as dI = 2^31 - 1 with sub = 1 (`offset::split_offset`). **Implemented (`planet-shape-0005`):** `geoid::GeoidGrid` (GeographicLib PGM loader, longitude wrap and pole reflection as in GeographicLib, bilinear and bicubic), `geoid_n`, `to_orthometric`, Slang `geoid_n_gpu` with `GeoidGpu`, `gpu::GeoidProbe`. The grid is read from `$STW_DATA/raw/egm2008/geoids/egm2008-2_5.pgm` (`tools/fetch_egm2008.sh`; provenance, checksums and license notes in `catalog/egm2008-2_5.stac.json`, the first STAC item in the repo, to move to `data-pipeline`'s catalog when that exists). Contract changes: `geoid_n_gpu` takes the grid texture and its description explicitly (a Slang module cannot own a binding). Not yet: `horizon_visible`.

## Budgets

- **GPU time:** no pass of its own. `rel_offset` runs inside `terrain`'s generation and vertex work; planned at most 0.05 ms of terrain's budget at the 447 m/s stress case (about 30 ALU operations per vertex; estimate).
- **VRAM:** at most 20 MB (GPU geoid grid).
- **RAM:** at most 100 MB (CPU geoid grid).
- **Disk:** at most 0.5 GB on `/data` (EGM2008 grids).

This fits the ARCHITECTURE §6 frame plan, which has no `planet-shape` line.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `planet-shape/geodetic_roundtrip_err_m` (numerical accuracy) | unit bench: 10^6 random points, heights -11 km to 10^7 m, including poles; checked against an exact reference | <= 1 µm | **8.0 x 10^-9 m** round trip (10^6 points); inverse vs 60-digit mpmath 2.1 x 10^-8 m worst over 1,000 fixture points up to 10^8 m; 26 ns forward, 144 ns inverse on the i7-11700 (shared machine, load 4 to 6) |
| `planet-shape/geoid_err_m` (data accuracy) | unit bench `planet-shape-geoid`: 10,005 area-uniform points against GeographicLib 2.5 GeoidEval (EGM2008 2.5'); GPU grid against CPU grid at 127,224 ocean points (of 2x10^5) | CPU <= 0.01 m; GPU <= 0.10 m over ocean | **CPU 3.5 mm** worst (p99 1.2 mm; bilinear identical to `GeoidEval -l` within its 0.1 mm print precision); **GPU 5' bicubic 0.059 m** over ocean (p99 0.012 m), 0.117 m over land; 18.7 MB VRAM. CPU 774 ns per call (loaded machine) |
| `planet-shape/gpu_offset_err_px` (numerical accuracy) | unit bench `planet-shape-gpu-offset` (GPU readback, 201,432 samples): node levels 0 to 29 at their 4 px draw distance, offsets 2^0 to 2^24 finest units from a level-16 anchor, and nodes on both sides of all 12 face edges (corners included). `coords-decades` and `coords-lateral-447` still use CPU offsets. | <= 0.01 px | **3.8e-4 px** worst (offsets seen from the anchor: relative error 4.1e-7 x 935 px/rad); 9.1e-6 px at the draw distance of every level; edge seams 7.0e-6 px; naive f32 fails from level 11 (870 px at level 29). RTX 4070 SUPER, driver 580.178.04 |
| `planet-shape/limb_px_err` (geometric test) | `planet-limb` (new: 10^7 m from the surface, 8 headings, silhouette against the analytic ellipsoid) | <= 0.25 px | not measured |
| `planet-shape/cell_area_ratio` (geometric property) | unit bench: all cells at level 10, on WGS84 | equals the projection's value (regression check, tolerance 0.001): 2.115 on WGS84, 2.0917 on the unit sphere. The former target of <= 2.09 was below what the S2 quadratic projection itself gives (S2 exact areas: 2.0917), so no implementation could meet it. | **2.115** (unit sphere 2.0917; edge ratio 1.822, sphere 1.807) |
| `planet-shape/s2_mismatches` (correctness test) | 10^6 random points, levels 0 to 30, against s2sphere 0.2.5 with latitude read as geodetic | 0 | **0** of 31.0 M (point, level) pairs, including the 198 within 1e-9 of a cell boundary |

## Reference material for evaluation

- NGA EGM2008 model and grids; GeographicLib (Karney) for geodesic, geodetic and geoid reference values.
- NIMA TR8350.2 (WGS84 definition).
- S2 Geometry `s2coords.h` (projections) as a test oracle.
- Cesium horizon culling (3D Tiles documentation, research 02 §1).

## Open questions

1. **S2 adoption.** See `procgen-core` Addressing: this layer adopts S2's faces, axes and quadratic projection so S2 libraries remain an exact oracle, but not S2 cell ids. Disagrees with the ARCHITECTURE §11 question 3 default. The tangent projection is more uniform (area ratio 1.41 vs 2.09) but needs tan and atan; reconsider if `procgen-core`'s isotropy metric fails.
2. **Atmosphere on an ellipsoid.** Hillaire-style atmosphere LUTs assume a spherical planet. The ellipsoid's radius varies by 21 km, more than twice the roughly 8 km scale height of the atmosphere. `atmosphere` must use a local osculating sphere (or equivalent) around the camera and state its error; flagging here because the architecture is silent on it.
3. **GPU geoid resolution:** answered by `planet-shape-0005`: 5' bicubic (18.7 MB). 15' fails by 9x over the ocean. If VRAM gets tight, a 15' grid of corrections would not help (the error is short-wavelength geoid signal over trenches and seamounts); the alternative is a 5' grid stored as residuals from a smooth model in 8 bits, not measured.
4. **Cube orientation.** Rotating the cube to put Utah at a face centre would remove the nearby face edge from the flight path, but it breaks S2 interop and the world must work everywhere anyway. Rejected; edges must simply work (`procgen-core-0007`).
5. **Research 02 says the cube face is 6,400 km.** That is wrong: a face spans about 10,000 km of arc (research 03 §5), and the equal-area mean cell edge at level 0 is 9,220 km (computed). Research 02's "about 40 levels to 10 µm" is unaffected (9,220 km / 2^40 = 8.4 µm).
6. **Who owns face-edge vertex canonicalization:** answered by `planet-shape-0003`: geometry does not need it. The vertex mapping is bit-identical from every face that contains a vertex, so canonicalization is purely `procgen-core`'s concern (hashing and lattice ownership).
7. **`procgen-core` spec points to make explicit** (found while implementing against its text): (a) `i` runs along S2's u (s) axis and `j` along v (t); "(i, j) orientation follows S2" is true but S2's Hilbert orientation bits are unrelated, so say it plainly. (b) A cell centre is s = (i + 0.5) / 2^level (S2 convention); vertices are on the finest grid. (c) Its Noise section repeats this layer's old Twin Peaks numbers (0.51 x 0.53 m, 75.4 degrees); the measured values are 0.526 x 0.509 m and 104.5 degrees between axes. (d) Its area ratio of 1.805 is the edge ratio (1.807 on the sphere at level 10).

## What remains unproven

S0 used a sphere of radius 6,371 km with vertices built on the CPU in f64. S1 was flat. Now measured: the geodetic-normal mapping, face edges and corners, and GPU vertex placement relative to anchors (`rel_offset`, as a function, read back from a compute shader). Not tested: `rel_offset` inside a real draw (rasterized, with the camera-cell path of `core-coords-0004`), the camera cell crossing a face edge (a node on face 2 cannot be offset from a camera anchor on face 4 with integer (dI, dJ): the GPU will need one camera anchor per nearby face, up to 3 at a corner), horizon culling, and limb accuracy. The geoid grid's own interpolation error against the full spherical-harmonic EGM2008 (GeographicLib states max 0.031 m for cubic) was not re-measured; `Gravity` from the same GeographicLib build could do it.

## Log

- 2026-12-10: `planet-shape-0005` (claude-agent-geo2). `src/geoid.rs`, Slang `geoid_n_gpu`, unit bench `cargo run --release --bin planet-shape-geoid [-- --quick]` (chart `tools/plot_geoid.py`, gallery 161), tests `tests/geoid.rs` with 1,005 GeoidEval vectors (`tools/make_geoid_fixture.py`; the bench uses 10,005 kept in `out/`). Reference: GeographicLib 2.5 built from source with `./configure && make` into `/data/stw/tools/geographiclib-2.5` (no cmake on this machine), grid `egm2008-2_5.pgm` (sha256 fab040a5...). **CPU bicubic within 3.5 mm of GeoidEval's cubic at 10,005 points** (a different 12-point fit on the same posts; p99 1.2 mm); bilinear equals `GeoidEval -l` to its print precision, which pins the loader, indexing and pole reflection. **GPU: 5' bicubic, 0.059 m worst over ocean (p99 0.012 m), 18.7 MB.** Table (ocean max / p99, m): 5' bilinear 0.23 / 0.039; 5' bicubic 0.059 / 0.012; 15' bilinear 1.48 / 0.27; 15' bicubic 0.94 / 0.20. f32 evaluation itself adds at most 6.4e-4 m. Ocean mask: 1 degree cells with no Copernicus GLO-30 tile (tile list fetched 2026-12-10; GLO-30 omits Armenia and Azerbaijan, which are forced to land). N at Twin Peaks -16.06 m, Great Salt Lake -17.09 m (spec estimate -17 m was close). The 2.5' grid cannot go to the GPU as one texture anyway: 8,640 columns exceed wgpu's default 8,192 limit.
- 2026-12-10: `planet-shape-0004` (claude-agent-geo2). Shader `rel_offset` (`shaders/planet_shape.slang`, Mapping point 3), f64 truth and f32 emulation in `src/offset.rs`, unit bench `cargo run --release --bin planet-shape-gpu-offset [-- --quick]` (chart `tools/plot_gpu_offset.py`, gallery 160), test `tests/rel_offset.rs` with a 400-row mpmath fixture (`tools/make_rel_offset_fixture.py`). **GPU readback: 9.1e-6 px worst at the 4 px draw distance of every level 0 to 29; relative error 2.6e-7 to 4.8e-7 of the offset at every size from 2 mm to 34 km (3.8e-4 px seen from the anchor); the same edge vertex placed from the two faces' anchors agrees to 7.0e-6 px on all 12 edges and at the corners.** Naive absolute f32 crosses 0.01 px at level 11 and reaches 870 px at level 29; at offsets of 1 to 2 finest units it returns zero or several times the true offset. The truth itself (the same algebra in f64) is within 5.4e-16 relative of mpmath. No series was needed (S2's quadratic is (4/3) x (1 + |x|) in x = s - 1/2). The GPU and the CPU f32 emulation agree to within the same 3e-7 relative; FMA contraction does not matter here.
- 2026-12-10: `planet-shape-0002` and `0003` (claude-agent-geo). Crate `stw-planet-shape`; unit bench `cargo run --release --bin planet-shape-report` (writes `out/planet-shape/report.json` and a scorecard line); charts `tools/plot_cube.py` (gallery 96, 97); reference vectors `tools/make_geodetic_fixture.py` (mpmath 60 digits plus PROJ 9.8.1, 1,000 points committed) and `tools/make_s2_fixture.py` (s2sphere, 4,000 points committed, 10^6 kept in `out/`). Geodetic: round trip 8.0e-9 m, inverse within 2.1e-8 m of mpmath, forward within 2.1e-8 m of PROJ, injected offsets (1 µm of height, 1e-9 rad of latitude, GRS80 instead of WGS84: 0.105 mm at the poles) all detected. Cube: 0 mismatches against S2 over 31 M pairs, edges and corners bit-identical, area ratio 2.115 (WGS84) / 2.0917 (sphere). Corrected four M1 numbers (area-ratio target, Twin Peaks (u, v), distance to the face edge, axis angle); see What reality looks like.
- 2026-12-10: Spec written, M0 to M1 (claude-agent-specs-a). Computed projection statistics, the position of The Dive on the cube (face 4, 233 km from the face 4 / face 2 edge), and the radial-displacement error (11.5 m at Twin Peaks). Follow-up tasks `planet-shape-0002` to `0006`.
