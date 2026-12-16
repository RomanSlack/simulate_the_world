# 02: Multiscale Rendering and World Representation

Research date: 2026-12-10. Scope: rendering and world-representation architecture for a seamless
~10^7 m to ~10^-5 m zoom at 100 FPS on an RTX 4070 SUPER (12 GB). Stack choice (Rust/wgpu) is covered
in a separate document; API capability questions are flagged here, not answered.

Markers: **PROVEN** = shipped in a product or reproduced widely. **DEMONSTRATED** = paper/demo with
numbers. **SPECULATIVE** = plausible, no known prior art at this scale. **UNVERIFIED** = claim found
only in secondary sources or my own estimate.

---

## TL;DR

1. No shipped system spans 12 orders of magnitude. Prior art covers pieces: planet to ground
   (Outerra, MSFS, Google Earth, Cesium), ground to hand scale (Ghost of Tsushima grass, UE5 Nanite
   Foliage), and molecule to cell scale (cellVIEW). The novel part is stitching them under one
   consistency contract, not any single renderer.
2. The world should be a **refinement tree**, not a scene: every node has an integer address
   (cube face, level, x, y), and a band-specific generator produces children *conditioned on the
   parent*, seeded by a hash of the address. Real data (DEM, land cover) conditions the top ~15
   levels; procedural generation conditions everything below. "Same blade of grass every visit"
   falls out of address-hashed seeds plus a deterministic generator.
3. Rendering back end: **one GPU-driven, cluster-based rasterizer with a visibility buffer**
   (Nanite/Bevy-meshlet style), fed by *generated* clusters held in a GPU cache keyed by node
   address (virtual-texturing style residency), plus **ray-marched volumes** for atmosphere,
   clouds and the microscopic band. Triangles stay the default primitive at every band; splats and
   neural fields are not needed for the core path and are speculative.
4. The hard problem is **appearance consistency across LOD**, not geometry: a forest seen from
   10 km must have the albedo, roughness and shadowing statistics of the trees you later land
   among. Prefiltering (LEAN/SGGX, hybrid mesh-volume LOD) is the relevant literature.
5. Precision: f64 (or i64 fixed point) world positions on CPU, camera-relative f32 on GPU,
   reversed-Z depth with a near plane that scales with distance-to-surface. f64 gives ~1 nm
   resolution at Earth radius, enough for 10 um cells. Never seed procedural content from float
   positions.
6. Lighting at 100 FPS (10 ms) on a 4070S: Hillaire-style atmosphere (~0.3 ms reported on a GTX
   1080) and Nubis-class clouds (~2 ms on PS4) are proven. Full path tracing with DLSS Ray
   Reconstruction is proven only at ~30 to 60 FPS-class base rates on this tier, so it does not fit
   10 ms. Plan for upscaled rendering plus probe/cascade GI and hardware-RT shadows where available.
7. Streaming load is proportional to camera speed divided by distance-to-surface. A
   "powers of ten" camera (speed proportional to altitude) gives constant load; 1000 mph at low
   altitude is the stress case, and below data resolution it becomes a *generation-throughput*
   budget (GPU ms), not an I/O budget.

---

## The problem in numbers

| Quantity | Value | Consequence |
|---|---|---|
| Scale range | 10^7 m (orbit view) to 10^-5 m (stomata ~20 to 50 um) | 12 decades; ~40 quadtree levels from a 6,400 km cube face to 10 um |
| f32 ulp at Earth radius (6.37e6 m) | 0.5 m | f32 world positions are unusable even at landscape scale |
| f64 ulp at Earth radius | ~0.93 nm | f64 world positions suffice down to the micro band |
| 1000 mph | 447 m/s, 4.5 m per frame at 100 FPS | At 100 m altitude the visible footprint turns over several times per second |
| Frame budget | 10 ms GPU and CPU, including generation | Every band's generator competes for the same 10 ms |
| VRAM | 12 GB | Resident set must be screen-error bounded, not area bounded |

---

## Proposed scale-band model

Bands are keyed by **camera distance to the nearest surface** (not altitude above sea level) and,
equivalently, by projected footprint per pixel. Overlap zones (shaded handoff ranges) are where
both representations exist and are cross-faded or geomorphed.

| Band | Camera distance | Footprint per pixel (1440p, 60 deg FOV) | Representation | Source | LOD handoff to next band |
|---|---|---|---|---|---|
| B0 Orbital | 10^7 to 2x10^5 m | ~5 km to 100 m | Cube-sphere quadtree terrain tiles; ocean as analytic surface; atmosphere LUTs (Hillaire); 2D/coarse 3D cloud field | Global DEM (Copernicus GLO-30/90), land-cover-derived albedo/BRDF | Quadtree split by screen-space error; aerial perspective shared across all bands |
| B1 Regional | 2x10^5 to 10^4 m | 100 m to 5 m | Same quadtree, finer levels; forests are a *material* (canopy BRDF, prefiltered shadowing); ray-marched volumetric clouds | 30 m DEM, then 10 m / 1 m 3DEP, 0.5 m Utah lidar for the Wasatch Front; NLCD/LANDFIRE land cover | Vegetation material must match the statistics of B2 instances (prefiltering contract) |
| B2 Landscape | 10^4 to 10^3 m | 5 m to 0.5 m | Terrain clusters (GPU-driven); trees as instanced aggregates: canopy impostors / voxel-brick LOD | Lidar DEM down to its 0.5 m limit; species/density from land cover + procedural placement | Impostor or voxel aggregate cross-fades to per-tree cluster meshes |
| B3 Local | 10^3 to 10^2 m | 0.5 m to 5 cm | Per-tree cluster meshes (Nanite-Foliage-like); rocks; **procedural terrain refinement below DEM resolution begins** | Procedural, conditioned on DEM + land cover + slope/aspect/moisture | Grass appears as density field / shell texture, then as blades |
| B4 Near-field | 10^2 to 1 m | 5 cm to 0.5 mm | Procedural grass blades generated per tile on GPU (Ghost of Tsushima style); shrubs; displaced terrain micro-relief; litter | Fully procedural, seeded by tile address | The one "hero" blade the camera approaches is promoted to a dedicated high-resolution generator |
| B5 Macro | 1 m to 10^-3 m | 0.5 mm to 0.5 um | Single-plant hero geometry: blade cross-section, venation, trichomes as geometry, soil grains; layered translucent leaf shading; macro-lens DOF | Procedural, seeded by blade ID + surface (u,v) | Surface shading (BRDF/BTDF) hands off to explicit epidermal cell geometry |
| B6 Micro | 10^-3 to 10^-5 m | ~0.5 um to 10 nm | Epidermal cells, stomata guard cells, trichome bases, cuticle wax as SDF / mesh-volume hybrid, ray-marched translucency; microscope-style optics (shallow DOF, transmitted light) | Procedural, seeded by leaf ID + cell lattice coordinates on the leaf surface | Terminal band (sub-cellular organelles optional, out of scope) |

Notes:
- B0 to B2 are **data-driven** (proven territory). B3 to B4 are **procedural-on-data** (proven in
  games, unproven at planetary extent). B5 to B6 are **procedural-only** and **SPECULATIVE** as
  a real-time continuation of a planetary renderer.
- The "hero promotion" in B4 to B5 matters: you cannot generate every blade on the mountain at
  cellular detail, only those within the footprint the camera can reach before the next frame
  budget is spent. The refinement tree already does this if leaves are subdivided only where the
  screen-space error demands it.

---

## Core architecture: the refinement tree

**Addressing.** One hierarchical integer key for everything: `(face 0..5, level, x, y)` on a
cube-sphere for terrain-attached content, extended with `(local octree index)` or
`(object id, sub-part, u, v)` for content attached to objects (a tree, a leaf, a blade). All seeds
are `hash(key, layer_id, world_seed)`. This is what Cesium 3D Tiles' implicit tiling does for
addressing (near-constant-time random access to any tile:
https://github.com/CesiumGS/3d-tiles/blob/main/Q-and-A.md) and what Horizon Zero Dawn's placement
system calls "deterministic and locally stable"
(https://www.guerrilla-games.com/read/gpu-based-procedural-placement-in-horizon-zero-dawn).

**Generators.** Each band (and each layer within a band: terrain, rocks, grass, trees, leaf cells)
is a pure function `generate(parent_payload, key, seed) -> payload`. Purity gives determinism,
cacheability, and parallel agent ownership (each layer has a typed contract and a test).

**Consistency contract (the important part).** For every generator: aggregate(children) must
match the parent within tolerance, for height, coverage, mean albedo, normal distribution, and
transmittance. This is the mipmap property generalized to geometry and appearance. Tests can be
automated: render node N, render its children and downsample, compare (an ideal target for
hill-climbing agents because it is a scalar loss).

**Caching and residency.** Generated payloads live in GPU pools keyed by address with LRU
eviction, exactly like virtual texturing / Nanite page streaming. Above data resolution, misses go
to disk/network; below it, misses go to a generator queue with a per-frame GPU-ms budget. When the
budget is exceeded, the parent node keeps rendering (graceful degradation, not holes).

**Speed vs load.** With screen-space-error LOD the resident node count is roughly constant; the
churn per second is about v / d (camera speed over distance to surface). A logarithmic zoom
(v proportional to d) is constant-cost. A constant 447 m/s at d = 100 m means the near-field set
regenerates several times per second: budget for that explicitly or clamp speed near the ground
(design decision, see Open Questions).

---

## 1. Planetary terrain LOD, streaming, caching

- **Geometry clipmaps** (Losasso and Hoppe 2004; GPU version in GPU Gems 2): nested regular grids
  centred on the viewer, refilled incrementally; constant rendering cost independent of terrain
  roughness; 20-billion-sample US dataset in 355 MB at ~90 FPS in 2005.
  https://hhoppe.com/proj/geomclipmap/ ,
  https://developer.nvidia.com/gpugems/gpugems2/part-i-geometric-complexity/chapter-2-terrain-rendering-using-gpu-based-geometry
  Weakness for us: planar, single-heightfield, assumes one viewer-centred focus, no overhangs.
  **PROVEN** for heightfields.
- **CDLOD** (Strugar 2010): quadtree of regular grid patches with per-vertex distance-based morph
  between levels, no popping, simple on GPU.
  https://github.com/fstrugar/CDLOD (paper: `cdlod_paper_latest.pdf` in that repo). Maps naturally
  onto a cube-sphere quadtree. **PROVEN**, a good default for B0 to B2 terrain.
- **Cube-sphere quadtrees with fractal refinement: Outerra.** Real elevation data of arbitrary
  resolution, progressively enhanced by fractal algorithms down to centimetre scale; logarithmic
  depth buffer for a 10,000 km far plane. https://outerra.blogspot.com/2009 ,
  https://www.gamedeveloper.com/programming/logarithmic-depth-buffer ,
  https://www.moddb.com/company/outerra/engines . This is the closest existing analogue to bands
  B0 to B3. **PROVEN** (shipped tech demo / product).
- **Cesium 3D Tiles (OGC standard)**: hierarchical tiles with per-tile geometric error,
  screen-space-error refinement, implicit quadtree/octree tiling where geometric error halves per
  level. https://github.com/CesiumGS/3d-tiles , https://portal.ogc.org/files/92685 .
  Worth copying as a *streaming/addressing model* even if we never consume 3D Tiles content.
  Google Photorealistic 3D Tiles are a global textured mesh served through this format
  (https://developers.google.com/maps/documentation/tile/3d-tiles); unusable for us (contains
  humans, baked lighting, licensing) except as a visual reference.
- **Microsoft Flight Simulator 2024**: photogrammetry and aerial imagery streamed as LOD tiles,
  plus procedural/ML-generated trees, buildings and grass across ~27 to 30 biomes; Asobo states
  ML was used to make the raw increase in terrain detail performant. No first-party technical talk
  found. https://news.xbox.com/en-us/2026/07/22/goodyear-blimp-now-available-microsoft-flight-simulator-2024/ ,
  https://www.techradar.com/gaming/consoles-pc/microsoft-flight-simulator-2024-ceo-on-how-the-team-achieves-about-4-000-times-more-detail-than-its-predecessor ,
  SDK biome sample: https://docs.flightsimulator.com/msfs2024/html/7_Samples_Tutorials/Samples/Sceneries/SimpleBiomes.htm .
  Internals **UNVERIFIED**. Known weakness reported by users: photogrammetry "melts" at low
  altitude, which is exactly the B2 to B3 handoff problem.
- **Data for the Salt Lake demo.** Utah AGRC/UGS 0.5 m lidar bare-earth DEMs covering most of the
  Salt Lake and Utah valleys and the Wasatch fault zone; statewide lidar products released 2024.
  https://gis.utah.gov/products/sgid/elevation/lidar/ ,
  https://gis.utah.gov/blog/2024-12-13-statewide-lidar-products-now-available/ ,
  https://geology.utah.gov/map-pub/data-databases/lidar . Global fallback: Copernicus DEM GLO-30.
  Land cover: NLCD and LANDFIRE (30 m, US). These give ~15 data-driven quadtree levels; everything
  below ~0.5 m is procedural.

**Recommendation.** Cube-sphere quadtree, CDLOD-style morphing within a band, 3D-Tiles-style
screen-space-error refinement and implicit addressing, Outerra-style "data then fractal" refinement.
At B2 and below, terrain tiles become clusters in the shared GPU-driven pipeline (section 2) so
terrain and vegetation share culling and the visibility buffer.

## 2. Virtual geometry and GPU-driven rendering

- **Nanite** (Karis, Stubbe, Wihlidal, SIGGRAPH 2021): clusters of ~128 triangles grouped into a
  DAG of simplification levels, per-cluster LOD selection with a view-dependent error, two-pass
  hierarchical-Z occlusion culling, software rasterization for small triangles, visibility buffer
  then deferred material evaluation.
  https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf
  **PROVEN.** Later: programmable raster and tessellation/displacement driven by procedural
  materials (UE 5.4+) https://www.unrealengine.com/tech-blog/bringing-nanite-to-fortnite-battle-royale-in-chapter-4 ,
  and **Nanite Foliage** (UE 5.7, experimental): assemblies for instance variation, skinning for
  wind (bones, not vertex offset, so cluster bounds stay tight), and far-LOD clusters replaced by
  up to 128 4x4x4 voxel bricks.
  https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage
- **Bevy meshlets** (Rust/wgpu, experimental): DAG building with METIS, software raster path,
  visibility buffer; needs 64-bit atomics (native only); author notes culling as the bottleneck.
  https://jms55.github.io/posts/2025-03-27-virtual-geometry-bevy-0-16 ,
  https://jms55.github.io/posts/2024-11-14-virtual-geometry-bevy-0-15 . The most relevant existing
  Rust code; read before designing.
- **Visibility buffer** (Burns and Hunt 2013, JCGT): store triangle/instance IDs, shade later; a
  natural fit when geometry is dense and materials are procedural.
  https://jcgt.org/published/0002/02/04/paper.pdf . Horizon Forbidden West used deferred texturing
  for foliage: https://www.guerrilla-games.com/read/adventures-with-deferred-texturing-in-horizon-forbidden-west
- **GPU work graphs + mesh nodes** (AMD/Coburg, HPG best paper): a whole procedural world
  generated and drawn on GPU each frame, including grass, with dynamic output sizes.
  https://gpuopen.com/learn/work_graphs_mesh_nodes/work_graphs_mesh_nodes-procedural_generation/
  D3D12-only today; equivalent behaviour on wgpu must be emulated with compute + indirect draws.

**Applicability to procedural geometry.** Nanite's DAG is built offline (expensive simplification).
For generated content there are two options: (a) generate at a target LOD directly (generator
takes "level" as input and emits clusters at that resolution), which is natural for heightfields,
grass and L-system plants; or (b) run a cheap runtime simplifier per node. Option (a) is strongly
preferred: the refinement tree *is* the LOD DAG, with node boundaries kept crack-free by shared
edge rules (as in CDLOD / implicit tiling). **SPECULATIVE** at our scale but conceptually close to
Nanite tessellation and work-graph generation, both shipped or demonstrated.

## 3. Representations beyond triangles

| Representation | Strength | Weakness | Best band |
|---|---|---|---|
| Triangles in clusters | Hardware raster, RT acceleration structures, mature tooling | Sub-pixel foliage aliasing, LOD of thin/porous geometry | B2 to B5 default |
| Heightfield tiles | Compact, trivially streamed and refined | No overhangs/caves | B0 to B3 terrain |
| SDF / ray marching | Exact procedural detail, smooth blends, cheap AO/soft shadow queries | Cost per pixel, hard to mix with raster at scale | B6 cells, B5 small features, GI proxy everywhere |
| Sparse voxels / SVDAG | Uniform LOD for porous geometry, compact | Blocky up close, animation is hard | B2 to B3 vegetation aggregates; GI proxy |
| Participating media | Physically correct for air, clouds, canopy-as-medium, translucent tissue | Expensive, noisy, needs temporal reuse | Atmosphere all bands; clouds B0 to B2; leaf interior B5 to B6 |
| 3D Gaussian splats | Photoreal from captures, LOD hierarchies exist | Captured not generated, relighting weak, VRAM heavy | Not needed in core path |
| Neural fields / neural materials | Compression, fast complex BRDF evaluation | Tooling, determinism, wgpu has no tensor-core access | Optional material compression later |

Sources: Aokana SVDAG open-world voxel framework (tens of billions of voxels, ~5% resident):
https://arxiv.org/abs/2505.02017 . Hierarchical 3DGS for kilometre-scale captures (Kerbl et al.
2024): https://arxiv.org/abs/2406.12080 . No prior art found for *procedurally generated* Gaussian
foliage or terrain; nearest are SDF-on-Gaussians (https://arxiv.org/abs/2507.15629) and Gabor-noise
splats (https://arxiv.org/abs/2504.11003): **SPECULATIVE**. Neural appearance models run inside a
real-time path tracer via tensor cores (https://research.nvidia.com/labs/rtr/neural_appearance_models)
and require cooperative-vector APIs (https://developer.nvidia.com/blog/neural-rendering-in-nvidia-optix-using-cooperative-vectors);
availability through wgpu is doubtful, check with the stack research.

**Recommendation.** Triangles + heightfields + participating media for the core. Voxel bricks as
the far-vegetation aggregate (validated by Nanite Foliage's choice). SDFs for the micro band and as
a coarse ray-query proxy for GI. Keep splats and neural fields out of the critical path.

## 4. Procedural refinement below data resolution (consistency, no popping)

Techniques that keep every level consistent with its parent:
- **Conditional refinement**: child = upsample(parent) + band-limited detail whose mean is zero
  over the parent footprint (Outerra-style fractal refinement on real DEM). Guarantees the coarse
  view never lies about the fine one.
- **Address-hashed seeding**: integer key hashing (e.g. PCG / xxhash style) instead of
  `fract(sin(x))` on float coordinates. Float seeds break across platforms and drift with origin
  shifts. Determinism must hold across GPU vendors: avoid transcendental functions and fused
  multiply-add differences in seed paths (integer arithmetic only). **UNVERIFIED** in the sense
  that cross-vendor bitwise determinism of float shader math is not guaranteed by WGSL; treat
  seeds and placement as integer-only.
- **Band-limited noise and analytic derivatives**: drop octaves above the pixel footprint so
  distant terrain does not alias or shimmer, and get normals without finite differences.
  https://iquilezles.org/articles/bandlimiting/ , https://iquilezles.org/articles/morenoise ,
  https://iquilezles.org/articles/filtering
- **Deterministic, locally stable placement**: point placement from per-cell hashed jittered
  grids / blue-noise tiles, so adding a finer layer never moves existing instances (Horizon Zero
  Dawn GPU placement: 500+ asset types, ~250 us GPU average).
  https://www.guerrilla-games.com/media/News/Files/GDC2017_VanMuijden_GPUBasedProceduralPlacementInHorizonZeroDawn.pdf
- **Object-attached sub-trees**: once an instance exists (a tree, a blade), its children are
  addressed relative to the instance (instance id, part, u, v), so leaf cells are stable even if
  the terrain tile containing the plant is regenerated or evicted.
- **Anti-popping at handoffs**: CDLOD geomorphing for terrain; dithered/temporal cross-fade for
  instance LOD swaps; density thinning with stable per-instance thresholds (instances fade in by
  hash order, not randomly per frame).

## 5. Vegetation at massive scale

- **Placement**: GPU rule-based placement from land cover, slope, altitude, moisture (Horizon
  Zero Dawn above). MSFS 2024 reports procedural vegetation across hundreds of species and 848
  ecoregions are addressable by add-ons (https://orbxdirect.com/product/burningbluedesign-global-vegetation),
  showing ecoregion-scale species tables are workable.
- **Grass**: Ghost of Tsushima generated blades procedurally on GPU per tile, with blade shape,
  bending, view-dependent widening, and wind, inside console budgets.
  https://gdcvault.com/play/1027214/ (talk: "Procedural Grass in Ghost of Tsushima", Wohllaib,
  2021). AMD mesh-shader grass: one workgroup per grass patch.
  https://gpuopen.com/learn/mesh_shaders/mesh_shaders-procedural_grass_rendering/ . **PROVEN** for
  the near field (tens of metres). Beyond that, grass becomes a terrain material with matching
  coverage, colour and directional shadowing.
- **Trees, far**: octahedral impostors (pre-rendered view atlas on an octahedron; used in Fortnite
  by Ryan Brucks; primary source not found in this pass, **UNVERIFIED** attribution), or voxel-brick
  aggregates (Nanite Foliage). Since we have no authored meshes, impostor atlases must be baked at
  runtime or offline from the procedural tree generator, keyed by species + seed class.
- **Trees, near**: procedurally grown (L-system / space colonization) per instance, emitted
  directly as clusters at the requested LOD; wind via a bone/skeleton hierarchy (Nanite Foliage's
  reason: keeps cluster bounds valid).
- **Appearance prefiltering** across the forest-as-material to impostor to mesh chain is the
  quality-critical part: Loubet and Neyret's hybrid mesh-volume LOD (macro surfaces as meshes,
  sub-pixel geometry as SGGX microflake volume) is the best reference.
  https://diglib.eg.org/handle/10.1111/cgf13138 , SGGX:
  https://research.nvidia.com/publication/2015-08_sggx-microflake-distribution
- **Transition into micro-structure**: blade is a parametric surface (u along length, v across);
  B5 adds venation ridges and trichomes as displacement/geometry on that parametrization; B6 tiles
  epidermal cells on the same (u,v) lattice, so the cell pattern is a deterministic function of
  blade id. **SPECULATIVE** (no prior art found for a continuous field-to-cell transition).

## 6. Lighting and atmosphere at 100 FPS

- **Sky/atmosphere**: Hillaire 2020 (EGSR, CGF 39(4)): LUT-based, ground to space, multiple
  scattering LUT, scales mobile to PC; used in Unreal. SIGGRAPH 2020 course slides report a total
  of ~0.31 ms on a GTX 1080 (slide layout makes per-platform attribution slightly ambiguous).
  https://diglib.eg.org/handle/10.1111/cgf14050 ,
  https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf .
  Bruneton 2017 reimplementation as a reference/ground-truth path:
  https://ebruneton.github.io/precomputed_atmospheric_scattering/ . **PROVEN**, and essential for
  the orbit-to-ground handoff because aerial perspective is what hides LOD seams at distance.
- **Clouds**: Nubis (Guerrilla): ~2 ms on PS4 for Horizon Zero Dawn; Forbidden West made clouds
  fly-through environments; Nubis Cubed (2023) moved to voxel cloud data.
  https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf ,
  https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20(Advances%202023).pdf . **PROVEN**.
- **GI options**:
  - DDGI probes: ~1 to 2 ms on a 2080 Ti in NVIDIA's numbers (2019).
    https://developer.nvidia.com/blog/rtx-global-illumination-part-i . Probe grids need
    cascading over a planet; good fit for B2 to B4.
  - ReSTIR GI / ReSTIR PT: high quality, typically 10+ ms at 1080p class on high-end GPUs
    (2026 NVIDIA ReSTIR PT paper: 12.6 ms vs 37.1 ms for the original).
    https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/lin2026restirptenhanced.pdf
    Too expensive for our 10 ms on a 4070S. **UNVERIFIED** scaling to our scenes.
  - Radiance cascades: 3D world-space version only appeared in 2026 (Split Radiance Cascades,
    Freeman, Sannikov, Pitt-Francis; arXiv 2607.20384; no timings in abstract).
    https://arxiv.org/abs/2607.20384 . **DEMONSTRATED**, early; promising for constant cost.
  - Path tracing + DLSS Ray Reconstruction: RTX 4070 reached ~90 FPS in Alan Wake 2 at 1440p only
    with frame generation and upscaling (NVIDIA figures); ~28 FPS native at 4K (secondary report,
    **UNVERIFIED** exact source); DLSS 4 transformer RR costs ~4 to 6% on a 4070 SUPER at 1440p.
    https://www.tomshardware.com/news/alan-wake-2-4090-130-fps-4k-maxed-out-ray-tracing ,
    https://www.techspot.com/article/2951-nvidia-dlss-4-ray-reconstruction/ . DLSS is an NVIDIA
    SDK; reachable from wgpu only via interop (check with stack research). Frame generation adds
    latency and must not count toward the 100 FPS target (and is unsuitable for VR).
- **Foliage is the GI-hard case**: thin translucent geometry, dense occlusion. Recommendation:
  prefiltered canopy transmittance in B1 to B2, DDGI-like or cascade probes plus screen-space
  terms in B3 to B4, explicit translucency/SSS models for leaves in B5 to B6 (Habel 2007
  real-time leaf translucency: https://www.cg.tuwien.ac.at/research/publications/2007/Habel_2007_RTT/Habel_2007_RTT-Preprint.pdf ;
  Wang et al. 2005 real-time leaves: https://graphics.cs.yale.edu/sites/default/files/leaf2005.pdf).

**Planning budget (UNVERIFIED estimate, 1440p output, DLSS/FSR-class upscaling from ~60% scale):**
geometry + visibility buffer 3 ms; material resolve 1.5 ms; atmosphere 0.4 ms; clouds 1.5 ms;
shadows 1 ms; GI 1.5 ms; upscale + post 1 ms; generation compute 0.5 to 1 ms (async where
possible). Total ~10 ms. Each line is a hill-climbing target with a hard cap.

## 7. Micro scale: macro surface to cells, stomata, trichomes

- **Prior art for multiscale zoom**: Fu and Hanson, power-scaled coordinates for human scale to
  observable universe, real-time (TVCG 2007):
  https://homes.luddy.indiana.edu/hansona/papers/cwfu-2007-powersof10.pdf . OpenSpace's Dynamic
  Scene Graph re-anchors the origin to the object of interest and renders Mars surface and the
  Milky Way together (Axelsson et al. 2017):
  https://alexanderbock.github.io/papers/eurovis17-axelsson-dynamic_scene_graph.pdf .
  cellVIEW renders up to 15 billion atoms at 60 Hz with procedural/instanced molecular LOD
  (Le Muzic et al. 2015): https://www.cg.tuwien.ac.at/cellview . None of these does
  *continuous procedural surface refinement* from landscape into tissue. **No direct prior art found.**
- **Proposed transition**: at B4 to B5 the surface BRDF/BTDF of the blade is the prefiltered
  average of the B6 cell geometry (cuticle specular, cell-wall scattering, chlorophyll absorption).
  When a cell spans more than a few pixels, explicit cells replace the averaged term. Cells:
  Voronoi/centroidal tiling elongated along the blade axis (grass epidermis has long cells in
  files), stomata placed in rows between veins, guard cells as paired SDF shapes, trichomes as
  tapered tubes. All seeded from (blade id, u, v cell coordinates). **SPECULATIVE.**
- **Look**: real microscopy is not "a camera very close to a leaf". Options to decide: (a) physically
  consistent macro-lens camera (extreme shallow DOF, diffraction limit, transmitted plus reflected
  light), or (b) a stylized "SEM/confocal" mode. (a) is consistent with photorealism; depth of
  field at micro scale is so shallow that focus stacking or a deliberate focal sweep is needed to
  see structure. Translucency/subsurface through cell layers requires ray-marched volumes or
  layered BSDFs; budget is available because B6 views contain little else.

## 8. Precision across scales

- **CPU**: world positions as f64 (or i64 fixed point at ~0.1 to 1 nm). Earth radius in f64 has
  ~1 nm ulp, adequate for B6. Alternatively store positions relative to the owning tree node
  (node origin as integer key + local f32 offset), which is naturally precise at every level.
- **GPU**: camera-relative (translated world space) f32. UE5 Large World Coordinates do this with
  double-float pairs and recommend camera-relative material math; their pre-5.4 jitter shows the
  failure mode. https://dev.epicgames.com/documentation/en-us/unreal-engine/large-world-coordinates-rendering-in-unreal-engine-5
- **Nested frames**: OpenSpace's attach-to-closest-object origin (above) and Fu/Hanson
  power-scaled coordinates are proven for astronomical ranges. For us, the natural nested frame
  is the refinement tree node nearest the camera.
- **Depth**: reversed-Z f32 depth with near plane = k * distance-to-nearest-surface; or Outerra's
  logarithmic depth (https://outerra.blogspot.com/2009). Reversed-Z is the modern default and works
  with hardware early-Z, unlike log depth written from the fragment shader.
- **Time/animation**: wind and growth phase must also be keyed by integer time ticks for
  repeatability. **UNVERIFIED** that this matters for the demo, flagged for completeness.

---

## Proven vs speculative

| Item | Status |
|---|---|
| Cube-sphere quadtree terrain with data then fractal refinement to ~cm | PROVEN (Outerra) |
| Screen-space-error tile streaming of global data | PROVEN (Cesium, Google Earth, MSFS) |
| GPU-driven cluster rendering + visibility buffer | PROVEN (UE5); experimental in Rust (Bevy) |
| Voxel-brick far LOD for foliage | Shipped experimental (UE 5.7) |
| Procedural grass fields on GPU | PROVEN (Ghost of Tsushima, many games) |
| Physically based atmosphere orbit to ground | PROVEN (Hillaire, Bruneton) |
| Fly-through volumetric clouds | PROVEN (Nubis) |
| Probe GI at ~1 to 2 ms | PROVEN on 2019 hardware; planet-wide cascading UNVERIFIED |
| 3D radiance cascades | DEMONSTRATED (2026 preprint) |
| Full path tracing at 100 FPS native on 4070S | Not achievable per current evidence |
| Procedural refinement continuing below grass into cells | SPECULATIVE |
| Appearance-consistent LOD from forest material to individual trees | Research-level (Loubet and Neyret 2017), not shipped at planet scale |
| Procedurally generated Gaussian splats | SPECULATIVE, no prior art found |
| All bands simultaneously at 100 FPS on 12 GB | SPECULATIVE |

---

## Risks

1. **Appearance popping, not geometry popping**: colour/brightness shifts at band handoffs
   (forest material vs instanced trees) are the most visible failure in MSFS-class products.
   Mitigation: consistency tests per generator pair as automated metrics.
2. **Generation throughput at speed**: 447 m/s near the ground can exceed the per-frame generation
   budget, causing blur/holes. Mitigation: speed proportional to altitude, predictive prefetch
   along the flight path, graceful parent fallback.
3. **wgpu feature gaps**: mesh shaders, 64-bit atomics, hardware ray tracing, DLSS, cooperative
   vectors are partly or wholly unavailable or experimental through wgpu (Bevy meshlets already
   require native-only 64-bit atomics). The architecture must have compute-only fallbacks.
   Coordinate with the stack research.
4. **Determinism across GPUs and versions**: float differences silently change "the same blade".
   Mitigation: integer-only seeding and placement; version the generators (world_seed includes
   generator version) and accept that a generator change is a world change.
5. **Foliage aliasing and temporal instability**: sub-pixel blades and leaves shimmer; upscalers
   and TAA smear them. Prefiltering and stable LOD thresholds are mandatory, not polish.
6. **Data contains humans**: bare-earth DEMs still contain road cuts, dams, the Bingham Canyon
   mine, causeways; imagery contains cities and baked shadows. A "de-humanization" pass (DEM
   inpainting, imagery used only for statistics) is required. Effort **UNVERIFIED**.
7. **VRAM ceiling (12 GB)**: virtual geometry pools, impostor atlases, cloud volumes, GI probes
   and DEM caches compete. Needs a global residency manager with per-band caps.
8. **Agent hill-climbing on local metrics** can optimize one band and break handoffs. The
   consistency contract and an end-to-end flight benchmark (fixed camera path, frame-time trace,
   image metrics at handoffs) must gate every change.

## Open questions

1. Is the target "1000 mph constant" or a logarithmic zoom whose speed scales with altitude?
   This changes the streaming/generation budget by orders of magnitude near the ground.
2. Output resolution and whether upscaling (DLSS/FSR/own TAAU) is acceptable for the 100 FPS
   figure. Is frame generation excluded (I assume yes)?
3. Is the micro band photoreal-optical (macro lens physics, DOF, diffraction) or a stylized
   microscope mode? Photoreal optics limits how much of a cell field is in focus at once.
4. How much real data to ship versus fetch: Utah 0.5 m lidar for the valley is tens to hundreds of
   GB raw (**UNVERIFIED**); a preprocessed, compressed tile pyramid is needed.
5. Botanical fidelity target: generic grass/conifer/aspen/sagebrush species tables, or
   species-accurate cell anatomy (e.g. C4 vs C3 grass leaf anatomy)?
6. Is time of day / weather dynamic? Dynamic sun forbids baked lighting in impostors and
   increases GI cost.
7. VR later implies ~2x pixels at 90 Hz and no frame generation; should budgets be set now to
   that tighter target?
