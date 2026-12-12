# Layer: Terrain micro-relief (`terrain-micro`)

**Maturity:** M1 (Specced), with an in-engine pass (terrain-micro-0002, prefiltered 0003) that passes the pop gate and is in the live app behind `--micro`; M2 needs the GPU budget met
**Bands:** B3-B5 (the 1 m blocks become geometry at about 240 m, as statistics before that; 0.1 mm sand grains at 1 cm)
**Depends on:** `terrain` (the surface drawn this frame: `vis.depth`; later a per-pixel normal), `render-core` (frame graph, `vis.depth`), `planet-shape` (geodetic frame of a region), `core-coords` (camera); later `soil` (ground recipe per map cell) and `geology` (lithology)
**Depended on by:** material resolve (today the app's `app.surface_resolve`), `lighting-gi` (sun visibility below `light.resolved_scale`), later `ecology` (where plants can root) and `ground-litter`

## Purpose

`terrain-micro` is **the ground below data resolution as discrete objects**: talus blocks, cobbles, gravel, soil crumbs and sand grains, generated from a measured particle-size distribution and drawn on top of the terrain the engine renders, so the ground gains detail continuously as the camera descends. Grains at least a few pixels across are drawn as geometry; smaller ones are statistics (their mean colour and shading), and each size class cross-fades from one to the other as the camera nears it. It outputs per pixel a displaced surface (normal and depth offset), an albedo ratio and a direct-sun factor (the grains' own sun visibility, normalized).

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
| B2 (10 to 1 km) | Statistics only: the grains' mean albedo and mean Lambert shading, normalized so the ground shows exactly the base albedo with flat shading (published `far_albedo` is the recipe's area mean) | Recipe statistics (`tables`) | The 1 m blocks start to become geometry at 4 px (about 240 m at 1080p, 60 deg) |
| B3 (1 km to 100 m) | Block octaves 1 m to 0.25 m as geometry on the terrain once 4 to 8 px across; finer octaves statistics | Recipe, integer-hashed grains | Continuous: one size class at a time cross-fades from statistics to geometry |
| B4 (100 to 1 m) | All block octaves to 7.8 mm, crumbs; per-pixel ray march through each octave's shell; sun visibility through the grains | Same | Continuous |
| B5 (1 m to 1 mm) | Sand grains to 0.1 mm, crumbs | Same | Below 0.1 mm nothing yet (grain surface texture is the next octave, S10 limit) |

The handoffs are not switches. Octaves of the same size form a group; a group is statistics while its grains are under `GEOM_PX` = 4 px at the pixel's footprint, then cross-fades to its geometry over a footprint factor of 2 (less where the next group is nearer: 1.9 between the two finest sand octaves). At most one group is in its cross-fade at any footprint. The pixel is `mix(A, B, g)`: A drawn with the groups already geometry, B with the cross-fading group added at full height. Neither A nor B depends on the footprint (the geometry never grows or moves), so the picture is a continuous function of the camera the level of detail is chosen from, with a per-frame change bounded by the cross-fade rate (terrain-micro-0003; 0002 grew each octave's height from 1 to 4 px, which flipped single jitter samples at the growing edges of every sub-pixel grain).

## How the pass works (normative)

1. **Inputs per pixel:** terrain's depth (`vis.depth`). The terrain point P0 is rebuilt camera-relative from depth. The base plane through P0 takes its slope from depth finite differences at plus and minus r px, with r covering about 0.5 m of ground (2 to 64 px). That slope is a continuous function of the pixel (fixed-offset differences of a C0 surface), so neighbouring pixels' rays never jump between base planes. A per-pixel tangent plane from the faceted mesh would: terrain's own refinement noise makes neighbouring 4 px triangles differ by about 0.2 rad, which would shift a ray's hit on a 1 m block by up to 20 cm.
2. **Ground function:** `H = T + max(0, max_{o in S} h_o) - m_all`, heights along the region's vertical. `h_o` is S10's grain octave at full height (4 quadrant cells x up to 4 slots, integer-hashed occupancy, size, rotation, shape, burial, lithology); `S` is the set of octaves drawn as geometry (render A: the groups fully converted; render B: plus the cross-fading group); `m_all` is the mean height with every octave drawn, one constant (Scale consistency).
3. **Camera-relative lattice (S17's precision finding):** each region (0.25 deg cells of latitude and longitude, planet-fixed anchor on the ellipsoid) has a tangent plane and a seed. The CPU places the camera on each octave's lattice in f64 (integer cell plus f32 offset in the cell); the GPU only adds the pixel's camera-relative offset, which is under about 1,000 grain sizes for every octave that is drawn. No absolute height or position ever enters f32.
4. **Level of detail:** from the footprint at the terrain point seen from the LOD camera (the camera itself in the engine; the previous frame's camera in the pop gate): the level (groups fully geometry), the cross-fading group and its weight g. Nothing else reads the footprint.
5. **March (grid traversal, terrain-micro-0004):** because H is a max, a ray's first hit with H is the earliest of its hits with each octave alone. Octaves are traversed once, coarse to fine, each only through its own shell `[-m_all, hmax_o - m_all]` and only up to the earliest hit so far; A's hit is taken before the cross-fading group, B's after it. Per octave the ray walks the dual cells (squares around lattice corners; a point there sees exactly the 2 x 2 cells `octave_eval` looks at) in ray order; each cell's grains are tested once, when the cell first joins a visited dual cell, on their exact outline chord (ray against the rotated ellipse), clipped where the ray is above the grain's height bound. Inside the chord the first root of ray height minus grain height is found by Newton from the left with the analytic shape gradient: the grain shape is concave inside its outline, so Newton never overshoots the first root and stops as soon as the ray rises over the grain. Stop when the next dual cell starts beyond the best hit. Height tolerance 0.05 px of footprint, at most 8 Newton steps per grain (unconverged = miss), at most 48 dual cells per octave. The 0003 fixed-step march (lateral step `min(0.25 d_o, 8 sqrt(d_o foot(t)))`, 16 steps, bisection to 2 px) is kept behind `FrameOpts::trace = false` for comparison. Shadows still use the fixed-step march (step 6).
6. **Shading inputs**, for A at its level and B at the next (one loop; B reuses A's normal, albedo and shadow when it hit the same grain): on a grain, the normal from central differences of that grain's height at a footprint, its albedo, and sun visibility through the shells of the octaves drawn (the same march toward the sun, binary per octave, skipped on faces turned from the sun); on the matrix between drawn grains, the base normal, the statistics-only octaves' mean albedo `E_F`, and their mean Lambert factors (`K_sky_F`, `K_sun_F(el)`) times the drawn octaves' sun visibility. Each level's albedo, sky and sun factors are normalized by that level's area means (tables). The outputs are `mix(A, B, g)` (normal renormalized).
7. **Determinism:** grain identity (which grain, octave, slot, lithology) comes only from integer hashes of (region seed, octave, cell, slot); positions and heights are continuous f32 values (CPU twin in f64, parity below).

## Scale consistency (AGENTS.md rule 4)

The tables in `src/tables.rs` are measured from the same grain function the GPU evaluates (CPU twin `src/ground.rs`: `point_sample`, `grain_normal`, `sun_visibility`, which repeats the GPU's shadow march step for step), on 4,096 shared sample points (common random numbers), one row per level (15 for the talus recipe). Built in about 0.3 s at startup.

- **Mean height:** the geometry is offset by `m_all` (3.05 cm for the talus) at every level, so it never moves with the footprint. The drawn ground's mean height at level l is then `m_l - m_all`; at the finest footprint of each level that is at most 0.18 px (test `mean_height_bias_is_sub_pixel`).
- **Statistics of the octaves not drawn (F):** mean albedo `E_F`, and the luma-weighted mean of the sky factor `0.6 + 0.4 n.up` and of the sun factor `max(n.l, 0) / sin(el)` over their true normals, at 8 sun elevations. Their own shadows are left out (S10 mode 2, which S10 measured as the better tail).
- **Normalization (the far field is the base):** the base albedo is what the ground looks like from afar (a measured albedo already includes its roughness), so every level is normalized so that the area means of albedo (`A_l`), sky-lit shading (`Sky_l`) and sun-lit shading (`Sun_l(el)`, grain normals and grain shadows included) equal the flat base. At level 0 (nothing drawn) the ratio and the sun factor are exactly 1: the pass leaves the far field as terrain shades it. For the talus at a 28 deg sun the drawn ground's mean sun shading is 0.82 of flat and its sky shading 0.90, so a resolved sunlit block face is brightened by about 1.2 to keep the mean.

Checks on 4,096 fresh points (`terrain-micro-harness cpu-check`): level albedo means within 0.36%, sky within 0.15%, sun within 3.6% (17 deg bin and up; the 5.6 deg bin is noisier, up to 5.7%).

## Inputs

- `vis.depth` (render-core, Depth32Float reversed Z with TEXTURE_BINDING): terrain's surface this frame.
- Per frame (CPU): the camera (`core-coords` `CameraState`), the direction to the Sun (ECEF), options (`FrameOpts`).
- Recipe: `GroundRecipe::talus_broads_fork()` for the whole planet (Open question 2).
- `terrain.normal` (terrain, terrain-0025): the normal terrain shaded with; the base of the published shading normal (rays still use the depth base plane).

## Outputs (contract)

GPU, registered with the frame graph by `TerrainMicro::new` (pass `terrain_micro.detail`, one compute dispatch, reads `vis.depth` and `terrain.normal`):

```text
terrain_micro.surface   Rgba16Float  xyz: shading normal, ECEF axes, unit
                                     w:   displacement along the view ray (m; < 0: nearer than terrain)
                                     sky pixels: (0, 0, 0, 0)
terrain_micro.material  Rgba16Float  rgb: albedo ratio: albedo = base albedo x ratio
                                     a:   direct-sun factor >= 0 (sun visibility through the grains times
                                          the level's normalization; about 1 on average, up to about 2):
                                          multiply the direct sun term by it;
                                          < 0 where no detail is drawn (keep terrain's own shading)
```

Normalized so that, shaded as `base x ratio x (E_sun max(n.l, 0) a + E_sky (0.6 + 0.4 n.up))`, the area mean equals the base albedo with flat shading at every footprint (tables). Changed in terrain-micro-0003: `a` was a visibility in [0, 1].

CPU (`stw-terrain-micro`): `TerrainMicro::{new, set_frame}`, `FrameOpts`, `Region::of(ecef)`, `tables.far_albedo` (the recipe's area-mean albedo), `ground::point_sample` (the CPU twin: height, top grain and albedo at a point, for placement by other layers).

Guarantees:
1. Mean height of the drawn ground over any footprint's area equals terrain's surface within half a pixel (test `mean_height_bias_is_sub_pixel`, 0.18 px measured); the area means of albedo, sky-lit and sun-lit shading equal the base's within 2 to 3% on fresh samples (test `tables_hold_on_fresh_samples`).
2. CPU twin and GPU agree within the S2 tolerance (0.37 mm) on heights, and on grain identity away from height ties (test `gpu_matches_cpu_twin`).
3. Every output is a pure function of (camera, Sun, recipe, region seed, terrain depth): no history.
4. The outputs are continuous in the LOD camera: a change of footprint never moves or grows geometry (pop gate in Metrics). Where nothing is drawn (every group still statistics), `a < 0` and terrain's own shading is kept, so from orbit the frame is unchanged.

## Budgets

- **GPU time:** target 1.5 ms p99 at 1080p below 10 m (the S10b target the task carries; measured 4.95 ms on the L40S and 12.0 ms on the 4070 SUPER, Metrics). ADR 0017 does not name a ground-detail line: its frame plan gives "terrain, soil and rock materials" 0.3 ms of material resolve and "rocks and other geometry" 0.1 ms of visibility below 1 km, which is far under what any measured ground renderer costs. The 1.5 ms needs an ADR 0017 amendment (Open question 1); measured cost in Metrics.
- **VRAM:** two Rgba16Float screen targets (16.6 MB at 1080p) plus under 8 KB of tables.
- **Disk:** none.

## Metrics

On the NVIDIA L40S pod (Vulkan), 2026-12-11, `terrain-micro-harness` (standalone pass harness: terrain gpu-driven graph, then this pass and a sun-plus-sky resolve; not the live engine) unless marked "live engine". Path `dive-orbit-to-summit` (5,301 frames, D is the camera's distance to the surface). Timing clocks sampled every 100 ms: L40S 2,280 to 2,520 MHz while busy; RTX 4070 SUPER 2,775 to 2,850 MHz (owner's desktop session active, another agent's process resident on the GPU).

| Metric | Bench scene / camera path | Target | Current (terrain-micro-0003) |
|---|---|---|---|
| `pass.terrain_micro` p99 below 10 m, L40S (1920x1080) | frames 3400-5300, 1 frame each | 1.5 ms | **2.61 ms** with the grid traversal (terrain-micro-0004; fails, -47%). By D: 10-100 m 2.54, 3-10 m 2.61, 1-3 m 2.45, 0.3-1 m 2.60, 0.1-0.3 m 2.63, under 0.1 m 2.30. Fixed-step march in the same run 4.92 (0003: 4.95) |
| same, RTX 4070 SUPER (reference machine) | same | 1.5 ms | **12.0 ms** with the fixed-step march (fails; grid traversal not yet measured here). By D: 10-100 m 6.91, 3-10 m 8.69, 1-3 m 8.11, 0.3-1 m 8.48, 0.1-0.3 m 10.5, under 0.1 m 12.4 |
| live engine `terrain_micro` group, `stw --headless --micro`, RTX 4070 SUPER | frames 3400-4777 (D 56 m to 0.24 m) | 1.5 ms; frame 10 ms | p50 6.67, **p99 8.00 ms**; whole frame GPU p99 **10.30 ms** (3.14 with `--micro` off) |
| `dive/pop_max_resolved` (ADR 0010 Am.1: share of pixels with resolved luma change over 2 levels, K=8, current vs previous frame's LOD camera) | frames 3400-5300 every 20 (95 frames), 1920x1080 | 1e-4 | **p99 9.6e-7, max 9.6e-7** with the fixed-step march (2 pixels; passes; 0002: p99 1.28e-2). Max change 3.0 levels, median frame 1.15. Grid traversal: 0 pixels at frames 3520, 3610, 3700 (max 1.17 levels); the 95-frame run is still to do |
| CPU vs GPU height (S2 tolerance) | 20,000 probe points 1 mm to 10 m from the camera | 0.37 mm | passes (`gpu_matches_cpu_twin`; 0002 measured 8.7 um max) |
| Mean height of drawn ground vs terrain | 4,096 fresh points, every level | half a pixel | 0.18 px worst (level 1, at its finest footprint) |
| Level means on fresh samples (albedo, sky-lit, sun-lit shading) | 4,096 fresh points, 15 levels, 8 sun bins | 2%, 2%, 3% | 0.36%, 0.15%, 3.6% (bins 17 deg and up; 5.7% in the 5.6 deg bin) |
| Rendered 16x16 block mean bias, detail on vs off (S7 method, 8-bit display luma) | frames 3400 (D 56 m) to 5100 (5 cm), 1920x1080 | abs mean bias under 2 levels where blocks hold many grains (D over 10 m) | 56 m: **+1.96** (mean abs 2.65, passes); 12 m: **+6.89** (12.0, fails); 3.7 m: +10.6; 1.1 m: +6.3; 0.38 m: +18.4; 0.14 m: +29.4; 5 cm: +2.0. The pass is now brighter than the base where geometry is drawn: the tables normalize area means, but a grazing view sees grain tops and lit faces and hides the matrix and shadowed sides (on screen at frame 3520 the mean albedo ratio is 1.04 to 1.06 and the mean sun factor 1.02 to 1.05 where groups are geometry, against 1.000 by area). Open question 6 |
| Albedo of the far field (recipe mean, sampled) | tables, all octaves resolved | published | sRGB-linear (0.203, 0.183, 0.165); the matrix alone (0.216, 0.138, 0.073) |
| From orbit, `--micro` on vs off (live engine, `orbit_shots_check.py` frames 0 to 2400, 960x540) | 5 stills | unchanged | max difference 1 code, check passes |

Where the time goes (harness `cost` mode, mean grain-function evaluations per pixel): D 40 m: march 5.3, bisection 0.5, shadow 5.4; 6.5 m: 12.1, 2.5, 9.0; 1.1 m: 14.2, 4.7, 10.0; 14 cm: 37.4, 6.9, 11.2. With every group statistics the pass costs 0.11 ms, so nearly all of it is the march and the shading; GEOM_PX 8 instead of 4 saves 0.8 ms at 10-100 m and almost nothing below 10 m, a step cap of 8 saves 1.2 ms under 0.1 m (silhouettes not checked).

## Reference material for evaluation

S10's licenced talus, oak litter and gravel fan photos (`bench/references/ground-manifest.json`, held out from the engine) and its `ground/realism_score`; not yet run on this pass (it needs the score views rendered through the engine).

## Open questions

1. **Budget.** ADR 0017's frame plan has no ground-detail line (0.3 ms material, 0.1 ms geometry for all rocks). Measured cost in Metrics; an amendment is needed whatever the final number is.
2. **Recipe per place (contract request to `soil` and `geology`).** One talus recipe is drawn everywhere today; the valley, the oak foothills and the fans need their own (S10 has two more). Proposed: `soil` publishes a recipe id per map cell, `terrain-micro` blends recipes by integer hash at cell borders.
3. **ADR 0009 (planet-fixed 3D surface fields).** The grain lattice is 2D in the tangent plane of a 0.25 deg region. Inside a region it is planet-fixed and seam-free; at region borders (about 28 x 21 km here) grains are cut along a line, and a camera that crosses a border near the ground sees every grain change (the region follows the camera). The ADR-conforming fix is a 3D lattice with grains assigned to the slab around the ellipsoid (8 to 12 candidate cells per evaluation instead of 4, cost to measure). Not needed for The Dive (one region), needed before free flight near the ground.
4. **Contract requests to `terrain`:** (a) a per-pixel smooth normal (and the app README's request 2: linear shading inputs); today the base slope is rebuilt from depth; (b) the boundary of open question 4 in terrain's README: terrain's procedural octaves continue down to 2 mm cells under the talus, so the ground is both fBm-rough and blocky. Proposal: below the coarsest grain octave of the local recipe (1 m on talus) terrain's refinement amplitude goes to 0 where the recipe has grains, and terrain-micro owns that roughness. (a) is `terrain.normal` since terrain-0025 (ADR 0028, Proposed): the published shading normal is the detail's tilt from the base plane, applied to terrain's shading normal (the base plane followed terrain's level-32 mesh faces at 2 cm and drew them as flat facets). Still open: a block's top follows terrain's normal under it (smooth relief at centimetres), where a rigid 1 m block should not; that needs terrain's normal prefiltered over about 0.5 m.
5. **Steep ground.** Heights are along the vertical; detail fades out between 64 and 75 deg of slope (base normal z 0.45 to 0.25). Cliffs need another representation (terrain open question 5).
6. **View-dependent means.** The tables normalize area means (a view from straight above), and the far field is exact. At grazing views the visible ground over-weights grain tops and lit faces, so the drawn ground renders 2 to 11 levels brighter than the base at 1 to 12 m (Metrics). Next step: tables of the mean over the first hits of parallel view rays (and the sun visibility seen along them), binned by view elevation like the sun bins, and normalize each pixel by its view bin. That needs a CPU first-hit march per octave (the twin of the GPU march) and a sun-view azimuth term for the sunlit-face bias.
7. **Cost.** Grid traversal (0004, path (a) below for the primary ray): 2.61 ms p99 on the L40S below 10 m, flat across bands; 4070 SUPER not yet measured (12.0 ms with the old march). Before it: 4.95 ms p99 (L40S) and 12.0 ms (4070 SUPER) below 10 m against 1.5 ms. Next: shadows by the same traversal (any-hit, skipping the hit grain; the CPU twin's `sun_visibility` and the tables must move with it), then half resolution. The pass is latency bound (0.1 to 0.2 ms per grain-function evaluation per pixel, about 10 times its arithmetic), with 11 to 70 evaluations per pixel. Paths, in order: (a) per-cell analytic marching (walk the quadrant cells the ray crosses and intersect each slot's grain directly instead of fixed steps through every octave's shell); (b) march at half resolution and upsample with depth; (c) shadows from the octave above only (shadows cost 0.8 to 1.2 ms). If 1.5 ms cannot be met, an ADR 0017 amendment for a measured ground-detail line.

## Integration in `apps/stw`

Done in terrain-micro-0003, behind `--micro` (off by default: over budget, Metrics). With `--micro`, `TerrainMicro::new` replaces the `terrain_micro.raster` slot (timing group `terrain_micro`), `set_frame` runs each frame, and `app.surface_resolve` reads `terrain_micro.surface` and `terrain_micro.material`: where `a >= 0` it recovers terrain's albedo from its shaded colour (divided by terrain's own sun and sky weights at the depth-derivative normal, floored at a quarter of flat ground's), multiplies by the albedo ratio, and shades with the ground's normal, the direct sun times `a` and `light.sun_vis`. Without `--micro` the resolve binds 1x1 stand-ins and is unchanged.

## Log

- 2026-12-11: terrain-micro-0004, part 1 (claude-agent-micro3, cut short by a session reset): the primary march is a grid traversal with per-grain Newton intersection (How the pass works, step 5). L40S p99 below 10 m 2.61 ms against 4.92 for the fixed-step march in the same run; the cost is now flat from 100 m to 5 cm (2.3 to 2.6 ms), so bisection and the silhouette step limit were the close-range cost. Pop check at 3 frames: 0 pixels. Silhouettes clean at 0.38 m. Not done: full pop gate, 4070 SUPER timing, shadow traversal, CPU twin of the traversal and its parity test, view-binned tables, `--micro` default. Next steps in the task file.
- 2026-12-11: terrain-micro-0003 (claude-agent-micro2): prefiltered sub-pixel grains. Octaves of one size form a group; a group is statistics (mean albedo, Lambert factors from true normals, per-level normalization) until 4 px, then cross-fades to geometry at full height over a footprint factor of 2, one group at a time; the geometry never moves with the footprint (constant mean-height offset). Pop gate passes (p99 9.6e-7 against 1.28e-2), so `--micro` is in the live app, off by default because the budget fails (L40S 4.95 ms, 4070 SUPER 12.0 ms p99 below 10 m) and the ground renders brighter than the base at grazing views (open question 6). Findings: (1) "same hit" in render B must compare the octave, not only the distance: a cross-fading grain hit on the last march step at the matrix plane has exactly A's distance, and reusing A's shading there drew a 2 px contour at every cross-fade front (pop 2e-3); found by dumping both renders' hits (harness `lvldump`). (2) From orbit the app's depth-derivative normal is noisy, and dividing by terrain's shading at it sparkled (0.08% white pixels); the pass now outputs "no detail" where nothing is drawn. The same division drew a bright fringe on skylines near the ground; the resolve floors it at a quarter of flat ground's shading. (3) Cost is not in the number of geometric grains: 4 to 8 px changes little below 10 m; 0.1 to 0.2 ms per evaluation per pixel says latency, not arithmetic.
- 2026-12-11: terrain-micro-0002 (claude-agent-micro1): crate `stw-terrain-micro`, pass `terrain_micro.detail` (S10's talus grains on the real terrain, octave fade 1 to 4 px, camera-relative lattice, zero-mean tables), standalone pass harness `terrain-micro-harness` (modes info, stills, consistency, pop, timing, parity, cpu-check). Numbers in Metrics, every attempt in `experiments.jsonl`. Findings: (1) Slang `continue` and `break` hang the kernel after naga again (journal 2026-12-10); the shader uses guards and loop flags only. (2) A fixed 0.25 d march step draws sawtooth silhouettes on blocks within a metre; a step of 8 sqrt(d foot) fixes most of it, and bisecting to 2 px instead of a fixed 6 halvings paid for it at 1 to 10 m (p99 4.11 to 2.70 ms at 3-10 m) but not under 0.3 m (2.7 to 4.8 ms). (3) The pop gate fails by about 100x at 10 to 56 m. The changed pixels are single-sample flips in the 1 to 4 px grains (a growing grain's edge crosses one of the 8 jitter samples: one flip is about 1/8 of the grain contrast, 10 to 40 levels), spread over the whole fine-gravel area, not a swap anywhere. Finer marching halved it (8.5e-3 at frame 3520 with 1/8 the step), grain shadows and a wider 2 to 8 px fade did not change it. The gate as written cannot pass any continuous morph of high-contrast sub-pixel geometry at K=8; the fix is to stop drawing sub-pixel grains as geometry (prefiltered appearance below about 4 px, S10's K factors) or an ADR 0010 amendment for continuous morphs (terrain-micro-0003).

- 2026-12-12: terrain-micro-0005, part 1 (claude-agent-terrain5). Block faces now meet through a concave quadratic smooth minimum (`EDGE_K` 0.08 shape units, GPU and CPU twin) instead of a hard crease. Rock blocks get texture in their own frame (`rock_tex`): one 3D value noise per octave from 32 to 0.5 mm, whose value modulates albedo (mineral speckle) and whose gradient is chip relief (height 0.15 x the cell), plus a bedding plane per block (3 to 30 mm bands). All terms are zero-mean and faded in from 4 to 2 footprints, with the footprint stretched by incidence. The texture is applied only in shading, so the statistics tables and the CPU-twin parity are unchanged. Live engine with `--micro --materials analytic`, L40S:
  - frames 3800 to 4700 unchanged; at 5000 and 5300 the blocks stop being flat colour (gallery 975, 976);
  - high-pass luma std at 5300: 0.032 to 0.235;
  - pop gate p99 2.9e-8, max 4.8e-7 (95 frames, 3400 to 5300);
  - orbit unchanged (max 1 code at frame 600);
  - cost: `terrain_micro` p99 2.64 to 2.81 ms, frame p99 4.87 to 5.03 ms (A/B interleaved x3).
  Open: no close-up reference photos for per-block variance at 1 m and 0.3 m (the talus set is shot from metres away), weathering rind, descent recording.
