# Layer: Shadows, sky light and global illumination (`lighting-gi`)

**Maturity:** M1 (Specced); crate `stw-lighting-gi` with the contract and stub passes (lighting-gi-0006); `lighting.sun` implemented with partial acceptance (lighting-gi-0004, in review). Frame order and light-input contract: [ADR 0011](../../docs/decisions/0011-lighting-frame-order-and-light-inputs.md) (Accepted 2026-12-11).
**Bands:** all (B0 to B6)
**Depends on:** `celestial` (Sun and Moon positions, angular radii, top-of-atmosphere irradiance), `atmosphere` (`sun_radiance`, `sky_irradiance`, `atmosphere.sky_sh9`, sky-view LUT), `clouds` (`cloud_sun_transmittance`, `clouds.sky_sh9`, `clouds.sky_view`), `terrain` (height pages and `terrain_height`), `render-core` (frame graph, `vis.buffer`, `vis.depth`, `vis.motion`, `color.hdr`, cluster pools, optional ray query), `core-coords` (camera-relative offsets, camera cell), `procgen-core` (integer hashing for sample sequences), `ecology` and plant layers (far-field BRDF bakes, leaf area density, later)
**Depended on by:** `materials` (every BRDF evaluates its light through this layer's buffers and Slang functions), `grass`, `shrubs`, `trees-conifer`, `flowers` (transmission, sky occlusion), `water-lakes` and `ocean` (`reflect_radiance`), `ecology` (the handoff from statistical to cast shadows), `camera-optics` (scene luminance), `bench` (light-transport tests against Mitsuba 3)

## Purpose

How light from the Sun, the Moon and the sky reaches every visible surface: whether the sun disc is visible from a point (shadows from mountains 20 km away down to a grass blade 2 cm away), how much of the sky a point sees (sky light and ambient occlusion), light bounced from the ground and terrain, the prefiltered environment for specular reflection, reflections of terrain in calm water, and the rule that keeps far-field lighting equal to the aggregate of near-field lighting. It publishes per-pixel **light inputs** (visibility, irradiance, prefiltered radiance) and Slang functions; it does **not** evaluate surface BRDFs and BTDFs (`materials`, and plant layers for leaf optics), scatter light in the air (`atmosphere`) or in clouds (`clouds`), compute where the Sun and Moon are (`celestial`), or apply exposure and tone mapping (`camera-optics`). Shadowing *inside* a far-field material cell (a forest canopy seen from 50 km) is baked into that material by `ecology`; this layer casts only shadows from geometry it can resolve.

## What reality looks like

| Quantity | Value | Source |
|---|---|---|
| Sun angular diameter | 0.53 deg (0.524 to 0.542 over the year) | `celestial` spec |
| Penumbra width | w = 0.0093 x (occluder-to-receiver distance): a grass tip 5 cm above soil 0.47 mm; a 1 mm hair 1 cm above a leaf 93 um; a 15 m fir crown edge 14 cm; a ridge 5 km away 46 m; a cloud base 2 km up 19 m | tan(0.53 deg), computed |
| Pixel footprint at 1080p, 60 deg vertical FOV | 9.7 x 10^-4 rad, so 9.7e-4 x D at camera distance D | 60 deg / 1080 px, computed |
| When a shadow edge is soft on screen | penumbra wider than a pixel when the occluder-to-receiver distance exceeds 0.104 D: contact shadows look hard, shadows of distant occluders look soft at every camera distance | ratio of the two rows above |
| Wasatch shadow length | relief about 2,150 m (Twin Peaks 3,453 m over a 1,300 m valley floor): 12.2 km of shadow at sun elevation 10 deg, 5.9 km at 20 deg, 3.7 km at 30 deg | terrain spec heights, computed |
| Direct normal irradiance, clear, valley floor, sun near zenith | about 1,100 W/m^2 (broadband Beer-Lambert with the atmosphere spec's optical depths: Rayleigh 0.083, background aerosol 0.05 to 0.10, ozone about 0.03). Replaced by libRadtran `edir` from atmosphere-0002 | computed from the atmosphere spec |
| Diffuse fraction of horizontal irradiance, clear sky | about 0.1 to 0.2 (Erbs et al. 1982 hourly correlation gives about 0.165 at high clearness index; exact value UNVERIFIED, superseded by libRadtran `edn`) | Erbs, Klein, Duffie 1982, Solar Energy 28(4) |
| Shadow-to-sunlit irradiance ratio, horizontal ground, sun at 60 deg | about 0.10 (sky about 100 of about 970 W/m^2), lower still where the occluder also hides sky. **This ratio is the single number this layer most needs to get right** | computed from the two rows above |
| Illuminance range | daylight about 10^5 lx; full Moon 0.32 lx above the atmosphere; clear moonless night of order 10^-3 lx | `celestial` spec (night value UNVERIFIED there) |
| Light under closed forest canopies | sunflecks supply 37 to 68% of seasonal total PAR beneath intact canopies: under trees the light is mostly sun through gaps, not diffuse bounce, so shadow resolution under trees matters more than diffuse GI | Canham et al. 1990, Can. J. For. Res. 20: 620-631 |
| Leaf area index | temperate evergreen forests 5.1 to 6.7 (highest natural class); deserts 1.3 +/- 0.9 | Asner, Scurlock, Hicke 2003, Global Ecol. Biogeogr. 12: 191-205 |
| Canopy gap fraction | P(theta) = exp(-G Omega LAI / cos theta), G = 0.5 for spherical leaf angles. Fir stand, LAI 6, clumping Omega 0.6 (UNVERIFIED range 0.5 to 0.8), sun 60 deg high: P = 0.125. Alpine grass, LAI 2, sun 30 deg high: 0.135 of the beam reaches the soil between blades | Nilson 1971; Ross 1981; computed |
| Leaf optics | near infrared: reflectance and transmittance both about 0.5; visible: chlorophyll absorbs, with a small green peak near 550 nm (visible reflectance and transmittance of order 0.05 to 0.15, UNVERIFIED until pinned from LOPEX93 by the plant layers) | Jacquemoud and Ustin 2019, *Leaf Optical Properties* |
| Backlit blade | transmitted radiance T E / pi: with T = 0.1 and E = 1,000 W/m^2 it is 32 W m^-2 sr^-1, close to sunlit soil at albedo 0.15 (48) and several times the blade's own shaded face. This is the glow of backlit grass on Twin Peaks in the morning | computed |
| Ground albedo | conifer forest 0.05 to 0.15; desert 0.20 to 0.45; fresh snow 0.8 to 0.9 | Oke 1987 (via the `ecology` spec); snow UNVERIFIED |
| Water reflectance | 0.02 at normal incidence (n = 1.33), rising to 1 at grazing: a calm tarn mirrors the cirque wall | Fresnel equations |
| Earth curvature on far horizons | drop d^2 / 2R: 196 m at 50 km, 785 m at 100 km (refraction coefficient about 0.13 reduces it by 13%) | computed |

## Decision 1: sun visibility is split along the shadow ray by occluder distance

The penumbra row above is the key fact. A shadow only has to be as sharp as its penumbra or the pixel, whichever is larger, and the penumbra grows with occluder distance. So each occluder range gets the cheapest representation that resolves it, and the ranges are combined along the shadow ray:

| Segment of the sun ray | Representation | Why |
|---|---|---|
| beyond r_h (far: ridges, mountains, the planet's limb) | **Horizon maps**: for each texel of a resident terrain page, the horizon elevation angle in 16 azimuth sectors (u16 each), from terrain farther than r_h (4 horizon texels at that page's level), Earth curvature and refraction included. Visibility is the fraction of the limb-darkened sun disc above the interpolated horizon, so the 46 m penumbra of a ridge 5 km away comes out analytically | **Sun-independent**: the sun can move (time of day, the time-slider) at zero cost, unlike shadow maps, whose cached pages all invalidate when the light moves (UE virtual shadow map docs). Also yields sky visibility and terrain bounce for free (Decision 2). Linear-time construction per direction (Timonen and Westerholm 2010) |
| r_c to r_m (mid: trees, boulders, cliffs, terrain detail below horizon-map resolution) | **M2: two cached, time-sliced sun shadow cascades** (S11 decision), 2048^2 depth each, rasterized from the sun through `render-core`'s cluster pipeline. Each cascade's extent is quantized to powers of two with hysteresis and addressed toroidally; a frame re-rasterizes only the band that scrolled in and the cells whose casters changed; a full redraw is time-sliced over 4 to 8 frames, keeping the old cascade until the new one is complete. Cascade 0 is fitted to the depth range of the receivers actually visible (previous frame's depth), not to [near, 16 d]: with a bounding-sphere fit of [near, 16 d] S11 measured texels of **0.020 d** (4.6 m at 228 m above ground), not the 0.009 d this spec first assumed. Grass and other blade fields are never drawn into a cascade (S11: under 0.01 visibility change). **Ray query is post-M2**: S11 rejected it under wgpu 31 on maintenance cost, and an ADR reopens it once wgpu has BLAS refit and GPU-written TLAS instances | Rasterized cascades are what M2 can depend on (ADR 0001: ray query is experimental). Their cost scales with caster triangles redrawn per frame, which caching bounds |
| 0 to r_c (contact: grass blades, pebbles, hairs, the blade's own base) | **Screen-space contact shadows**: 16-step march toward the sun in `vis.depth`, r_c = min(2 m, 40 px of footprint) | Millimetre texels over a meadow are unaffordable in a shadow map; contact shadows have hard edges anyway (0.104 D rule) |
| below the resolved scale (unresolved roughness, sub-pixel blades, canopy interiors) | **Statistical**, owned by the material that omits the geometry: masking-shadowing of omitted terrain octaves (Smith form with the slope variance `terrain` knows analytically), canopy gap fraction for grass density fields, `ecology`'s baked far-field BRDFs | Lighting cannot shadow geometry that is not drawn. See Decision 4 |

**Combination.** For opaque occluders a point sees the sun only if no segment blocks it, so visibility is the **minimum** of the segment terms, not their product: where two representations overlap (the same ridge in a cascade and in the horizon map) the minimum does not double-darken the penumbra, the product would. Cloud transmittance (`clouds::cloud_sun_transmittance`) is an independent medium and **multiplies**. Atmospheric transmittance is already inside `atmosphere::sun_radiance(pos)`, per point, so terminator reddening across the B0 disc is correct.

**Key light.** One body gets the full shadow path: the Sun while any part of its refracted disc is above the apparent horizon at the camera (accepting `celestial` open question 5: below 100 km camera height, lighting uses the refracted direction), otherwise the Moon if it is up. The other body, when up, gets horizon and cloud visibility only. When the Sun sets its direct term is already zero, so the switch cannot pop.

**Why not ray tracing for everything now?** Spike S2 showed ray query *works* on this driver. The blocker is acceleration-structure maintenance for geometry that is generated live and moved by wind:
- wgpu 31's `AccelerationStructureFlags::ALLOW_UPDATE` is documented as "currently this is unimplemented and will build as normal" (`wgpu-types-31.0.1/src/ray_tracing.rs`), so every wind-animated BLAS is a full rebuild each frame;
- TLAS instances live in a CPU-side `Vec<Option<TlasInstance>>` and BLAS sizes are CPU-declared, against a GPU-driven residency design (S1b, ADR 0001: few large dispatches, CPU cost per call 0.5 to 2.9 us);
- no BLAS memory budget exists yet: tens of bytes per triangle over a 16.8 M triangle terrain pool alone (`terrain`: 131,072 slots x 128 triangles) would not fit, so only casters near the sun frustum can be in it.

What would make RT the default: `vulkaninfo` on the reference machine (checked 2026-12-10, driver 580.178.04) reports **`VK_NV_cluster_acceleration_structure` and `VK_NV_partitioned_acceleration_structure`**. These build acceleration structures from clusters of up to 256 triangles with GPU-written arguments, which matches `render-core`'s cluster format (at most 128 triangles, 256 vertices) and our GPU-driven residency; NVIDIA claims up to an order of magnitude faster builds for such geometry (vendor claim, unmeasured here). wgpu does not expose them, so this is a `wgpu-hal` escape hatch that ADR 0001 allows per pass behind an ADR. Spike S11 measures wgpu ray query and, optionally, this path against the raster cascades.

## Decision 2: sky light is one horizon integral with two horizon sources; no probe GI at M2

Outdoors in daylight the indirect light that matters is, in order: sky light seen through the gaps the surroundings leave, light bounced off nearby terrain and ground, then multiple scattering inside canopies. Interiors, where probe GI earns its cost, barely occur on the Dive.

- **Sky visibility** is the cosine-weighted integral, over azimuth, of the sky arc above the horizon angle h(phi). GTAO (Jimenez et al. 2016) evaluates exactly this from screen-space horizons. This layer feeds it **h(phi) = max(h_screen(phi), h_far(phi))**: screen-space horizons for near geometry within the GTAO radius, horizon-map angles for far terrain. One integral, two sources, so near and far sky occlusion agree by construction. Output: sky visibility, a bent normal, and a cone for specular occlusion.
- **Sky light** = atmosphere/cloud sky radiance (SH9) integrated over the visible cone (ambient aperture form, Oat and Sander 2007) at M2. The Mitsuba comparison decides whether a better integral is needed.
- **Occluded directions are not black.** Directions below h(phi) see terrain, whose radiance is approximated as ground albedo x ground irradiance / pi (camera-local mean at M2), plus GTAO's multi-bounce fit for near geometry. A snowfield or a bright playa lights the shaded wall opposite it; a black occluded hemisphere would make every cirque too dark.
- **Specular environment:** a GGX-prefiltered cube (6 x 64^2 with mips) built each frame from `atmosphere.sky_view_lut` and `clouds.sky_view`, attenuated by the specular-occlusion cone.

**Why no probe GI (DDGI, GI-1.0, Lumen-class) at M2, with numbers:**

| Method | Published cost | Fit for us |
|---|---|---|
| DDGI irradiance probes | diffuse 1.0 ms, glossy 1.1 ms, RTX 2080 Ti, 1080p (McGuire, GTC 2019); needs ray-traced probe updates | Planet-scale cascading unproven (research 02); leaks through thin foliage; needs the same acceleration structures as RT shadows |
| GI-1.0 (screen probes + hash-grid world cache) | 1.9 to 3.4 ms, RTX 3080, 1080p, 1/4 spp (Boisse et al. 2023, Table 1) | Over the whole 2.0 ms lighting line alone |
| Lumen | budgeted at 4 ms (60 fps) and 8 ms (30 fps) at 1080p on consoles (Epic Lumen performance guide) | Twice our whole line |
| ReSTIR GI | adds 8 to 18 ms at 1080p on an RTX 3090 (Ouyang et al. 2021) | Out |
| 3D radiance cascades | demonstrated 2026 (research 02), no timings | Too early |

The expected payoff is also small where the Dive spends its time. Under a fir canopy, sunflecks carry 37 to 68% of the light (Canham 1990), which is a shadow-resolution problem. On the open summit, sky plus terrain bounce dominate shaded surfaces, which Decision 2 covers. So probe GI is **not specced for M2**. A 0.30 ms slot is held in the budget, and `lighting.irradiance_err` against Mitsuba in the `forest-edge` and `cirque` scenes decides at M3 whether to spend it (a sparse clipmap of irradiance probes traced against a coarse proxy is the candidate). If those scenes pass without probes, the slot goes back to the frame headroom.

## Decision 3: foliage transmission is the material's; visibility is two-sided

Leaves and blades transmit (backlit blade row above). This layer's visibility terms never use n.l: they are visibility of the sun disc *from the point*, valid for both faces, and `sky_irradiance` takes any normal, including -n for the back face. The plant layer's material multiplies them by its BRDF and BTDF. For grass and canopies drawn as density fields (B2 to B4 far field), the beam that reaches the soil and the lower blades is the gap fraction above. Plant layers publish leaf area density per cell; this layer's `canopy_transmittance` turns it into transmittance along the sun ray, so grass shadows its own base before the blades are geometry, and the value matches what the blades produce once they are (Decision 4).

## Decision 4: multi-scale consistency (far-field lighting equals aggregated near-field lighting)

ARCHITECTURE.md section 4 requires that aggregating children reproduce the parent. For lighting this means: **the mean outgoing radiance of a footprint rendered at band b equals the box-filtered mean of the same footprint rendered with the finer representation, under the same light.** Spike S7 already measured the failure this layer must prevent: unresolved terrain roughness darkens every LOD split by 0.14 to 0.22 8-bit levels, -3.0 levels over 20 levels, invisible to geometric pop metrics. Rules:

1. **Every occluder scale is counted exactly once.** Each pixel has a resolved scale `s_res = max(geometry LOD error at the pixel, the finest shadow technique covering it)`. Above `s_res` this layer casts shadows; below it the material's statistical term does (masking-shadowing of omitted octaves, gap fractions, `ecology`'s bakes). This layer publishes its part as `light.resolved_scale` per pixel; materials take the max with the cluster's `lod_error_m`.
2. **Far-field materials are lit with external visibility only.** `ecology`'s baked RossThick-LiSparse kernels already contain the canopy's self-shadowing and multiple scattering, so this layer adds terrain, cloud and resolved-caster visibility, never sub-cell AO, on those materials. When a stratum cross-fades to instances (`band_blend`), the material blends its bakes with the same weight while this layer's cast shadows fade in: `ecology/handoff_luma_step` and `lighting.consistency_luma_bias` measure that step.
3. **The bakes use this layer's reference.** `ecology-0008` bakes far-field BRDFs from renders of the near-field generators. Those renders must use the Mitsuba light-transport setup defined below (same sun disc, sky, and leaf transmission), or the far field and the near field are lit by two different physics.
4. **Horizon maps at every level read the same area-weighted height pyramid as the terrain**, so a coarse horizon is the horizon of the coarse surface, and the max over levels makes the combined horizon monotone under refinement.
5. **Measured, not assumed:** the S7 method with lighting on, per handoff (Metrics).

## Representation per scale band

| Band | Sun and Moon visibility | Sky and indirect | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Horizon maps of coarse terrain levels (mountain shadows near the terminator are kilometres long); cloud column transmittance; atmosphere transmittance per point | Sky irradiance must vary across the disc (night side zero), so the camera-local `atmosphere.sky_sh9` is wrong here: needs a ground-irradiance LUT E(height, cos sun zenith) from `atmosphere` (request, Open question 2). Far-field materials carry canopy shading | none: horizon levels refine with the terrain pages; checked by `lighting.consistency_luma_bias` |
| B1 (200 to 10 km) | Horizon maps; cloud shadow map cascades | Same LUT, then SH9 below 10 km; GTAO starts to see terrain relief | Far cascade switches on below 10 km of camera distance, faded over 10 to 7 km; the minimum combination makes the overlap invisible |
| B2 (10 to 1 km) | Horizon + far cascade (texel about 0.29 d) for tree aggregates, cliffs and ridgelets; clouds | SH9 sky through GTAO plus far horizon; terrain bounce | Near cascade fades in below 1 km |
| B3 (1 km to 100 m) | Horizon + both cascades: per-tree shadows; canopy transmittance for grass density fields | same | Contact shadows switch on as blades become geometry (r_c grows with the footprint) |
| B4 (100 m to 1 m) | Horizon + cascades + contact shadows for blades and pebbles; leaf transmission two-sided | same; GTAO resolves clumps and blade bases | At 40 mm (S8's surface-to-relief handoff) the hero organ's relief march casts its own micro-shadows; this layer keeps supplying direction, disc radius and visibility from outside the organ |
| B5 (1 m to 1 mm) | Same, in the hero local frame (`core-coords`); the 0.53 deg disc makes 93 um penumbrae from 1 mm hairs, which the relief march resolves | same | none |
| B6 (1 mm to 10 um) | Light source only: direction, irradiance, visibility of the organ point; transmitted microscope illumination belongs to `camera-optics` | sky irradiance at the organ | terminal |

## Inputs

- `celestial`: `SkyState` Sun and Moon ECEF positions, angular radii, `sun_disc_radiance(mu)` (limb darkening), `sun_irradiance_toa`, `moon_irradiance_toa`, refracted direction (open question 5 there).
- `atmosphere`: Slang `sun_radiance(pos_rel_camera)`, `sky_irradiance(normal)`, `sky_radiance(view_dir)`; `atmosphere.sky_sh9`, `atmosphere.sky_view_lut`, `atmosphere.transmittance_lut`; CPU `sun_radiance_at`, `transmittance` for the reference export. **Request:** a ground-irradiance LUT E(height, cos sun zenith) for B0 and B1.
- `clouds`: Slang `cloud_sun_transmittance(pos_rel_camera)` (shadow map cascades within 200 km, column beyond); `clouds.sky_sh9`, `clouds.sky_view`; tolerance 0.02 absolute vs CPU.
- `terrain`: resident height pages and their page table on the GPU (area-weighted, relative heights), `terrain_height` in Slang, `height_at` on the CPU for the horizon reference. **Request:** expose the height page cache as a shared frame resource (`terrain.height_pages`). **Requests from lighting-gi-0002:** (1) a residency event list (pages that became resident this frame), so horizon generation does not re-run selection; (2) residency for horizon generation: a horizon page of level L reads levels L down to L - n within 256 cells of each level around the page (about 9 x 9 pages per level, 5,041 data pages for the 1,540 pages of the Dive), more than the view needs; missing pages fall back to coarser ones (less accurate, never a hole); (3) a CPU height query that evaluates only the data surface (no procedural octaves) by page key, which `horizon_ref` now gets by calling `Terrain::eval` with the data level.
- `render-core`: `vis.buffer`, `vis.depth`, `vis.material_id`, `vis.motion`, `color.hdr`, `frame.uniforms`, cluster pools and `ClusterHeader` (to rasterize shadow cascades through the same culling and visibility code with a sun camera), optional `EXPERIMENTAL_RAY_QUERY`.
- Plant layers (later): leaf area density per cell for `canopy_transmittance`; `band_blend` per stratum.
- `procgen-core`: `seed4` integer hash for per-pixel sample sequences; blue-noise masks are generated by code at build time (void and cluster), never authored files (hard rule 1).

## Outputs (contract)

**Units:** radiance and irradiance in the atmosphere convention (W m^-2 sr^-1 and W m^-2 per linear Rec.709 channel). Visibilities are unitless in [0, 1]. Buffers are at `render_resolution`.

GPU resources:

| Resource | Format | Meaning | Written by |
|---|---|---|---|
| `light.key` | uniform | key body (Sun or Moon), camera-relative direction, angular radius, secondary body direction and irradiance | `lighting.sun` |
| `light.sun_vis` | `R16Float` | visibility of the key body's disc from the pixel's surface point: min(contact, cascade, horizon) x cloud transmittance. Two-sided (no n.l) | `lighting.sun` |
| `light.sky_vis` | `Rgba8Unorm` | x: sky a level receiver sees over the terrain (no normal enters it: for plants, foam and water; 1 without a horizon page), y: sun reaching the ground around the pixel (cloud and terrain shadow), z: cosine-weighted sky visibility for the pixel's normal, w: mean sun cosine of the terrain that hides the sky, times cloud, for bounce. Read it through `shaders/one_light.slang` (ADR 0145) | `lighting.sun` |
| `light.resolved_scale` | `R16Float` | metres: occluders larger than this are shadowed by this layer; smaller ones belong to the material's statistical term (Decision 4) | `lighting.sun` |
| `light.env` | cube 6 x 64^2 `Rgba16Float`, 7 mips | GGX-prefiltered sky and cloud radiance at the camera | `lighting.env` |
| `light.reflection` | `Rgba16Float`, water pixels only | radiance reflected by water: screen-space reflection of the opaque frame, falling back to the horizon panorama, then `light.env` | `lighting.reflect` |
| `light.horizon_pages` | storage, 16 x u16 per horizon texel, one page per resident terrain page | horizon elevation per azimuth sector (curvature and refraction included); also used by `water-lakes` for terrain silhouettes | `lighting.horizon` |

Slang module `lighting` (what materials call; never re-implement):

```
KeyLight key_light(uint2 pixel, float3 pos_rel_camera);  // dir, radiance = atmosphere::sun_radiance(pos) x light.sun_vis, disc radius
float3 sky_irradiance(uint2 pixel, float3 n);            // any normal, including -n for transmission; sky SH x visibility cone + terrain bounce
float3 sky_specular(uint2 pixel, float3 r, float roughness); // light.env x specular occlusion
float3 reflect_radiance(uint2 pixel, float3 dir, float roughness); // water: from light.reflection (request from water-lakes accepted)
float  canopy_transmittance(float3 pos_rel_camera, float3 dir, LadQuery lad); // Beer-Lambert through a leaf-area-density field
float  resolved_scale(uint2 pixel);
```

CPU side (tests and the reference export):

```rust
pub enum LightingMode { Live, HistoryFree { spp: u32 } }       // bench sets HistoryFree for golden frames
pub fn horizon_ref(lat: f64, lon: f64, azimuth: f64, pyramid: &HeightPyramid) -> f64; // f64 brute force, curvature + refraction
pub fn key_body(sky: &SkyState, camera: WorldPos) -> KeyBody;  // the switching rule above, for tests
pub fn export_mitsuba(scene: &BenchScene, t: SimTime, out: &Path) -> MitsubaManifest; // geometry from the layers' CPU generators
```

**Frame order (requires an ARCHITECTURE.md section 6 change, ADR via lighting-gi-0006).** Light inputs depend only on depth and geometry, so `lighting.horizon`, `lighting.sun`, `lighting.sky` and `lighting.env` run **after the visibility buffer and before material resolve**; each material's resolve pass then evaluates its own BRDF with these inputs (no ubershader; ARCHITECTURE section 6b). `lighting.reflect` runs after opaque material resolve and before `water.surface`. Section 6 currently lists lighting after volumes.

**Determinism rules (normative):**
1. All outputs are ephemeral per-frame values (ADR 0008 point 2): GPU floats allowed; nothing persists in `world-state`.
2. Discrete choices (cascade fits, which horizon pages exist, which casters enter a cascade or a BLAS, key body) are functions of integer keys and the CPU's f64 camera pose, never of GPU float comparisons.
3. Sample sequences come from `seed4(pixel, frame_index, pass_id, world_seed)` and code-generated blue noise. No unseeded randomness, no clock.
4. **No float atomics in any accumulation** (summation order varies run to run). Use integer or fixed-point atomics or fixed-order reductions.
5. Every temporal estimator has a **history-free equivalent**: the same estimator with more samples in one frame and no reuse (GTAO 16 slices x 32 steps; contact shadows at full step count; ray-query shadows at 64 disc samples). `HistoryFree` frames are what golden images, determinism hashes and the Mitsuba comparison use. `Live` frames are deterministic after a fixed warm-up from a fixed start (the lead's rule for clouds, 2026-12-10); the bench may hash those too. Image hashes are per (GPU, driver) (bench open question 4).

## Budgets

ARCHITECTURE.md section 6 gives "Lighting / GI / shadows" **2.0 ms**. Kept, split as below. Worst point: landing at Twin Peaks (B4, grass blades, trees within 1 km, a tarn in view). Proposed `bench/budgets.toml` lines:

| Pass | M2 content | GPU ms |
|---|---|---|
| `lighting.horizon` | horizon pages for newly resident terrain pages, amortized (Timonen 2010: 1024^2 x 64 directions at 23 fps on a GTX 280; scaled by about 50x nominal FP32 to this GPU and 16 directions, about 0.25 ms per 10^6 texels, UNVERIFIED) | 0.10 |
| `lighting.sun` | 2 cached, time-sliced cascades (raster through render-core), contact shadows, horizon and cloud terms, penumbra, `light.resolved_scale` | 0.80 |
| `lighting.sky` | GTAO at half resolution (0.5 ms on a PS4 at 1080p, Jimenez et al. 2016; this GPU is many times faster) + far-horizon merge + bent cone + bounce + filter | 0.30 |
| `lighting.env` | prefiltered cube from the sky views | 0.05 |
| `lighting.reflect` | SSR + horizon panorama, only when water pixels exist | 0.25 |
| held: `lighting.indirect` | probe GI only if M3 metrics demand it; otherwise returned to headroom | (0.30) |
| margin | | 0.20 |
| **Total** | | **2.00** (M2 spend 1.50) |

- Above 10 km camera distance (B0, B1) cascades and contact shadows are off: about 0.4 ms total, which leaves room in the frame where `clouds` takes its full 1.5 ms.
- Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450), `lighting.sun`: olympus-air 0.79 / 0.80, vv001 0.72 / 0.73, vv014 0.64 / 0.64, owner 0.37 / 0.38, Dive at 88 m 0.19 / 0.19. Horizon pages ran no job (still camera). Before sky train S6, so without `lighting.local` and the longer contact rays. The RTX 4070 SUPER has not been timed on this build.
- **The 0.80 ms sun line is the risk.** Two cascades re-rasterize every caster in them. Raster cost on this GPU: 0.33 ms for 2.45 M triangles (render-core metrics). B4 content will have several times that, and wind animation defeats page caching (UE docs: World Position Offset "always invalidates cached pages every frame"). S11 measured: two uncached cascades 2.5 to 3.2 ms p99; the cached scrolling proxy 0.36 to 0.50 ms p99 on segments without a full redraw and about 3 ms on redraw frames. Time-slicing the redraw is estimated at 0.8 to 1.2 ms on redraw frames, not yet measured; if it measures over 0.80, S11's fallback request is about 1.2 ms (sun 0.80 plus 0.40 from other lighting slices). Cached cascades with swaying trees are not measured.
- **CPU:** at most 0.15 ms per frame (cascade fits, horizon page bookkeeping, at most 12 dispatches and draws). The RT path must also fit this, including TLAS upload.
- **VRAM:** 128 MB on the raster path: cascades 2 x 16.8 MB (D32), horizon cache 64 MB (512 pages of 64^2 texels x 32 B), light buffers about 20 MB, history about 8 MB, panorama 2 MB. The RT path may add up to 256 MB of acceleration structures (S11 must measure).
- **Disk:** 0 for the runtime. Mitsuba references live in `$STW_DATA/bench-refs/lighting/` with manifests in `bench/refs/public/lighting/`, as `clouds-0003` does.

## Metrics

The truth reference is **Mitsuba 3** (ARCHITECTURE.md section 6b), rendering scenes exported from the engine's own CPU generators at a fixed `SimTime` (wind frozen), never re-implemented in Python:
- light: the Sun as a limb-darkened disc inside an 8192 x 4096 lat-long environment map (about 12 px across the disc; disc integral checked against `sun_irradiance_toa` x transmittance), plus sky radiance from `atmosphere`'s CPU functions;
- integrator `path`, max depth at least 64 (foliage), 4,096 spp, and a noise estimate from two independent seeds (as `clouds-0003`);
- `scalar_rgb` for the transport comparison and `scalar_spectral` once, to measure RGB-vs-spectral error separately (ARCHITECTURE open question 8);
- leaves as two-sided reflect plus diffuse transmission (`principledthin` with `diff_trans`, or a small Python BSDF; decided in lighting-gi-0003);
- binary sun visibility from Mitsuba's `Scene.ray_test` with 256 disc samples.

Bench scenes (`bench/scenes/lighting/`): `meadow-patch` (10 x 10 m alpine grass on Twin Peaks terrain, sun 20 and 60 deg), `cirque` (2 x 2 km terrain only, low sun, deep shadow, snowfield), `forest-edge` (fir stand next to meadow, 300 x 300 m), `gnomon` (a 10 m pole and a 100 m ridge of known shape on flat ground).

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `lighting.irradiance_err` (physics): mean irradiance on receivers, sunlit and shadowed pixels separately, vs Mitsuba | `meadow-patch`, `cirque`, `forest-edge`, HistoryFree | sunlit <= 3%, shadowed <= 15% (provisional; tightened to 2x reference noise after the first run) | not measured |
| `lighting.sun_vis_err` (data accuracy): fraction of receiver pixels with abs(V - V_ref) > 0.1, V_ref from `ray_test` | `meadow-patch`, `forest-edge`, frames 1300/1800/2299 of `stress-1000mph-100m` | <= 2% raster path; <= 0.5% to adopt RT | lighting-gi-0004 (stand-in scenes, CPU 256-ray reference, L40S): forest-edge 0.45% to 7.2% HistoryFree over 3 views (2 pass), meadow-patch 41% to 62% (fails: blades below the resolved scale). Earlier, S11 stand-in scene (not the bench scenes, reference = 256 cone rays on the same geometry): A 0.6% to 33% per pixel (4x4 footprint 0.7% to 47%), wgpu ray query 0.4% to 37% (4x4 0.1% to 10.5%); both far from target at altitude |
| `lighting.shadow_tip_err_px` (geometry): pole and ridge shadow tip vs the analytic tip from `celestial`'s sun direction; penumbra width vs 0.0093 d | `gnomon` at sun 10, 30, 60 deg | tip <= 1 px; penumbra within 20% where wider than 3 px | lighting-gi-0004, HistoryFree: tip 1.48 / 0.78 / 0.52 px (10 deg fails), penumbra ratio 0.99 / 0.965 / 1.008 |
| `lighting.horizon_err_deg` (data accuracy): horizon pages vs `horizon_ref` (f64 brute force, curvature, refraction) | 10^4 random points x 16 sectors over the Salt Lake pages at every data level | p99 <= 0.25 deg (half the sun's diameter) | lighting-gi-0002, GPU: p99 0.005 (L9) to 0.215 (L23) deg at 10^4 texels, every level L9 to L23 passes; generation 0.035 to 2.11 ms per page, 4.9x over the 0.10 ms budget on the Dive mean |
| `lighting.consistency_luma_bias` (consistency contract): S7 method with lighting on: frame vs a one-level-finer render, 16 x 16 block means, per handoff | `dive-orbit-to-valley`, `meadow-patch` zoom | abs(bias) <= 0.5 8-bit levels per handoff; cumulative <= 2 levels over the Dive | not measured (S7, no lighting: -0.14 to -0.22 per split from roughness alone) |
| `lighting.temporal_err`: Live vs HistoryFree FLIP p95, and flicker (consecutive-frame FLIP minus the HistoryFree sequence's) | `twin-peaks-walk`, `stress-1000mph-100m` | p95 <= 0.05, flicker <= 0.01 (provisional) | not measured |
| `lighting.determinism`: HistoryFree image hash identical across two runs; Live hash identical after 60 warm-up frames from a fixed start | `dive-orbit-to-valley` frames 0, 1000, 3000 | identical | stub HistoryFree frame hash identical across 2 runs and a process restart (`46a4a6fe5a40b0c4`, RTX 4070 SUPER, driver 580); real passes not yet |
| `pass.lighting` GPU ms p99, and each line above | `dive-orbit-to-valley`, `twin-peaks-walk`, `stress-1000mph-100m` | <= 2.0 ms total, each line within budget | `lighting.sun` (lighting-gi-0004, L40S at 2,520 MHz, stand-in paths): stress 0.250 ms p99, landing 0.570 ms p99 (max 0.80). Earlier, S11 stand-in: A 2.5 to 3.2 ms p99; cached-cascade proxy 0.36 to 0.50 ms p99 without full redraws, about 3 ms with one |

Perceptual realism (`flip_vs_mitsuba` as a report, photo-matched shadow and sky patches) comes at M3, only after the blind human study (ADR 0005).

## Horizon pages (lighting-gi-0002)

Code: `src/horizon.rs` (f64 `horizon_ref`, the f64 twin of the kernel, limb-darkened disc fraction), `shaders/horizon.slang` (`cs_horizon`), `src/horizon_gpu.rs` (stand-in page pool and hash table, jobs, dispatch), `examples/horizon-bench.rs` (`err`, `sunvis`, `arrivals`, `timing`, `render`; GPU stages write to `$STW_DATA/derived/lighting/horizon/`, CPU stages compare). Seeds: lighting-gi's layer id from procgen-core, version 2.

**Reference.** `horizon_ref` marches a great circle in normal space from the observer's geodetic normal (arc length on the sphere of the Euler radius at that azimuth), positions from WGS84 `point_from_normal`, heights from terrain's own CPU evaluator (`Terrain::eval` of the deepest data page at or above the level, no procedural octaves), from r_h = 4 cells to 150 km, steps max(cell/16, 2.5e-4 d). Elevation = atan2 of the local up component plus k d / (2 R0), k = 0.13. Converged: halving both steps moves p99 by at most 0.003 deg. Unit tests: smooth ellipsoid dip, analytic cone, analytic sphere cap (all within 0.003 deg).

**Kernel design (measured on the f64 twin first, 150 texels per level, `experiments.jsonl`).** Each texel marches its own 16 rays from its own sample height (no per-level pages to combine): segment 0 reads level L over [4, K] cells, segment n reads level L - n over (K/2, K] cells of that level, nearest first, to 150 km. K = 256 (K = 64 gave p99 0.60 deg at L23 because coarse area means flatten ridges; 128 gave 0.35). Steps grow as sqrt(distance) from 0.25 cell to 2 cells. Within 2 km samples follow a straight lattice line from the texel; beyond, the great circle (the lattice line drifts off the true azimuth). Rejected: a shared far grid (p99 0.30, max 2.7 deg), deconvolving the area means (under 0.01 deg gain for twice the taps). Samples per ray: 16 (L9) to 910 (L23). This is spec Decision 1's "levels combine by maximum" done per texel along the ray, not as a maximum of per-level pages: a per-level maximum mixes horizons from different observer heights and over-reads coarse ridges.

**Result (GPU, 10^4 random texels x 16 sectors per level, AOI 40.40 to 40.90 N, 111.50 to 112.10 W).** `lighting.horizon_err_deg` p99: L9 0.005, L10 0.020, L11 0.029, L12 0.052, L13 0.064, L14 0.086, L15 0.101, L16 0.110, L17 0.119, L18 0.127, L19 0.133, L20 0.177, L21 0.196, L22 0.209, L23 0.215 deg (L23 computed on the L40S pod; max 1.13 deg). Every level passes. Bias is negative (horizons slightly low, -0.001 to -0.03 deg) from coarse-level smoothing. GPU vs the f64 twin: p99 under 0.01 deg, so f32 is not the error.

**Sun-disc visibility** (2,000 random points per level, bilinear texels, linear in azimuth, random sun azimuth; mean abs error at sun 2 / 5 / 10 / 20 deg): L11 0.014 / 0.000 / 0.000 / 0.000; L14 0.053 / 0.032 / 0.010 / 0.001; L17 0.051 / 0.033 / 0.013 / 0.009; L20 0.026 / 0.021 / 0.021 / 0.018; L23 0.026 / 0.019 / 0.026 / 0.017. The metric is the mean (lead decision 2026-12-11), so L14 and L17 at 2 deg fail by 0.003 and 0.001. p95 is 0.000 to 0.010 except L14 and L17 at 2 deg (0.45, 0.46) and 5 deg (0.09, 0.08): per point the error is often total (2 to 12% of points over 0.05). Error budget (600 points): azimuth interpolation across 22.5 deg sectors is almost all of it (L17 at 2 deg: 0.042 of 0.045; generation error 0.004; spatial interpolation 0.003). With 24 sectors the azimuth term drops to 0.027 at L17, 2 deg. The format (16 sectors), not the generator, sets this number.

**Cost (exclusive `tools/gpu-lock`, RTX 4070 SUPER, P0 throughout, 2,475 to 2,790 MHz of 3,105, load average 24 to 33 with the owner on the desktop).** Per page: L9 0.035 ms, L13 0.39, L17 1.08, L20 1.62, L23 2.11 ms. Arrivals on `dive-orbit-to-valley` (terrain's CPU `select` per frame, WGS84 camera, pages at L9 and finer, 512-page LRU cache): 1,540 pages over 4,279 frames, at most 6 per frame. Replayed on the GPU with one dispatch per frame: p99 5.14 ms, max 9.56 ms, mean 0.49 ms per frame. **Gap: 51x at p99 if generated on arrival, and 4.9x on the mean, so amortizing alone cannot reach 0.10 ms.** The per-texel march does about 60 M height samples per L23 page; the spec's method (Timonen and Westerholm 2010, a sweep per direction with a convex hull) is linear in texels per direction and is the next step. Alternatives: K = 128 (half the cost, p99 0.30 deg at L23), or bake horizon pages in the data pipeline (they depend only on measured data pages).

**Gallery:** `gallery/2026-12-11/570-lighting-horizon-wasatch-morning.jpg` (shadows from pages alone), `571-lighting-horizon-vs-reference.jpg` (pages vs `horizon_ref` at the exact sun azimuth, level 17: mean |d visibility| 0.013, 2.5% of texels over 0.05, on the grazing shadow edge across the valley floor).

## Horizon sweep (lighting-gi-0009)

Code: `shaders/horizon.slang` `cs_sweep` (f64 twin: `src/horizon.rs` `sweep_texel` = `sweep_near` max `sweep_far`), `src/horizon_gpu.rs` (`HzJob::slice`, `strip_groups`), `examples/horizon-bench.rs` (`far-diag`: GPU sweep output vs the twin; `timing` part 3 replays the app's one-slice-per-frame scheduling). Defaults: `KernelParams { near_cells: 16, line_spacing: 0.5 }`; `near_cells = 0` gives the 0002 per-texel march (still in `cs_horizon`).

**Method.** Not the convex-hull sweep of the spec: per sector, parallel lattice lines 0.5 cells apart (direction and metres per cell from the page centre, `sector_geo`); a workgroup of 256 threads takes a group of 4 strips (2 cells across) and samples its 5 lines once, from the group's exit point outward, with the per-texel march's sqrt-growth steps and its level-per-segment reads (great circle beyond 2 km). Per line it keeps g = h - x^2 / (2 R_eff); each texel takes the maximum slope in g on its two lines beyond 16 cells (exact under the sphere model, chunks of 16 samples skipped by a slope bound), lerps the two lines, and maxes with its own near field [4, 16) cells (texel's own great circle beyond 2 km, straight lattice line nearer, sphere-model elevation). `cs_horizon` then only packs those pages. A job's `out.yz` selects sector pairs, so the app spreads one page over several frames.

**Accuracy (GPU, 10^4 texels x 16 sectors, same points as 0002).** `lighting.horizon_err_deg` p99: L9 0.0045, L10 0.020, L11 0.031, L12 0.056, L13 0.071, L14 0.084, L15 0.098, L16 0.102, L17 0.110, L18 0.122, L19 0.128, L20 0.166, L21 0.187, L22 0.203, L23 0.211 deg. Every level passes 0.25 and is within 0.02 of 0002 (worst +0.007 at L13; L14 to L23 are better). GPU vs twin p99 under 0.006 deg. Rejected on the twin: lines 1 cell apart (L22 0.232 with near 16), near field 8 cells (L9 0.033, L13 0.094), near field on the page-centre lattice line (L9 0.113: the face distortion across a coarse page), near field on the line's great circle traced back from the group exit (L9 0.16 deg off). The GPU `sin` has about 4e-7 absolute error, so arc angles under 0.03 rad use series (`sin_arc`, `vers_arc`); without them L23 was 0.9 deg off the twin.

**Sun-disc visibility** (2,000 points, mean abs error at 2 / 5 / 10 / 20 deg): unchanged from 0002 to 0.001 at every level (L14 0.053 / 0.032 / 0.010 / 0.001, L17 0.051 / 0.033 / 0.012 / 0.009). 24 sectors (300 points, azimuth-interpolation term at 2 deg): L14 0.047, L17 0.021, L20 0.021, L23 0.015 (16 sectors at L17: 0.042).

**Cost.** One page alone, 1 sector pair (the app's slice at L15 and finer), ms: RTX 4070 SUPER 0.030 (L9) to 0.057 (L17) to 0.079 (L23); L40S 0.027 to 0.053 to 0.077. Whole page (8 pairs): 4070 SUPER 0.12 (L9) to 0.44 ms (L23), was 0.035 to 2.11; L40S 0.067 to 0.245. `horizon-bench timing`, amortized replay (one slice of the queue head per frame, pairs per level from the one-page latency under 0.08 ms: L9 4, L10 to L14 2, finer 1 on the 4070 SUPER): 4070 SUPER (exclusive lock, desktop in use, 2,790 MHz p50) mean 0.062 ms, p50 0.067, p90 0.07 to 0.09 per level, p99 0.22 to 0.27, max 0.63 to 0.77 (spikes at every level alike, clock dipped to 210 MHz once); L40S mean 0.057, p50 0.070, p99 0.100. The bench's arrival pattern (every terrain page, 1,644 pages) outruns this: 945 pages left at the end, latency p50 439 frames. The app's clipmap needs far fewer (below).

**In the Dive app (L40S, exclusive lock, golden path, `--once --stats`).** `lighting.horizon` p50 / p99 / max: before 0.0014 / 0.623 / 1.221 ms, after 0.0014 / 0.088 / 0.097. GPU total p99 1.573 to 1.181 ms. The finest level is now chosen up to L21 (4.8 m texels, was L18, 38 m): 265 pages generated (was 162), clipmap complete on 2,668 of 4,279 frames (was 4,132); missing fine pages fall back to coarser ones meanwhile.

**Next.** (1) The 4070 SUPER p99 spikes: check whether they are the desktop (4 monitors) or data dependent, by rerunning with the desktop idle; per-frame rows are in `timing_amortized.json`. (2) Latency: pairs per frame from a measured per-GPU table (the L40S fits 2 pairs at L15+), or a slice that is a range of strip groups. (3) Stills at a low sun (gallery 900, 901): the stair-steps are gone at 190 m, but frame 3600 shows a straight shadow seam at a clipmap page boundary while finer pages are still missing; blend across levels or wait for a level to be complete before using it. (4) The convex-hull sweep (amortized O(1) per texel) would cut the 8-pair page cost, which now sets throughput, not the 1-pair latency.

## Sun visibility (lighting-gi-0004)

Code: `src/sun.rs` (key body, cascade planner, passes), `shaders/sun_cascade.slang` (caster cull and depth raster), `shaders/sun_vis.slang` (the per-pixel pass), `src/sun_scenes.rs` (bench scenes and a frame rig; not engine code), `examples/sun-bench.rs` (`gnomon`, `err`, `overlap`, `timing`, `cache`, `images`, `probe`), `tests/sun_gpu.rs`. Enabled by `LightingDesc::sun = Some(SunDesc)`; per frame the caller passes a `SunFrame` to `Lighting::write_sun`.

**Passes (timing group `lighting.sun`).**
1. `lighting.sun_cascades` (Copy kind, raw encoder): one compute dispatch culls `cull.candidates` (bounding spheres against the planned redraw rectangles, excluded layers skipped: grass by default) into per-region caster lists with indirect args; then for each cascade layer one render pass with `Load`, and per scissored piece a clear draw (z = 1) and a `draw_indirect` of that region's casters. Depth `Depth32Float`, 2048^2, a 3-layer array: two live cascades and one spare for the time-sliced redraw.
2. `lighting.sun` (Raster): full-screen pass writing `light.sun_vis` and `light.resolved_scale` (both `R16Float`) and `light.key`.

**Cascade fit (normative deviation from S11, determinism rule 2).** S11 suggested fitting cascade 0 to the previous frame's receiver depth range. That is a GPU readback driving a discrete choice, which determinism rule 2 forbids, so the fit comes from the CPU f64 pose only: cascade 0 half-width = k0 x height above ground (k0 = 2, at least 16 m; k0 = 4 is worse on the gnomon, better on forest edge-agl30, see results), cascade 1 = 16 x cascade 0, both rounded up to powers of two with 40% hysteresis, centred on the camera (rotation-invariant: turning the head never redraws). The window origin is the camera snapped to whole texels, so a translation scrolls by whole texels and only the band that entered is drawn (toroidal addressing). The depth window is +-16 km along the sun around the camera, re-centred (full redraw) when the camera drifts by a quarter of it.

**Redraw policy (Live).** Steady flight: scroll bands only. A level change, a sun step above 1 texel at the cascade half-width (2/2048 rad, 0.056 deg), or a depth-window drift starts a redraw into the spare layer while the old layer stays in use, then swaps. The redraw is sliced by caster, not by area: slice i draws the candidates whose cluster id = i (mod S) over the whole window, S = max(4, candidates / 4096), so every redraw frame rasterizes about the same work. Row strips were tried first: near the camera the pool is densest, so the middle strips of a cascade 1 redraw cost 10 to 20x the outer ones (9.5 ms of cascade raster on one landing frame). A jump larger than the window redraws at once. HistoryFree: both cascades are drawn in full every frame from that frame's inputs (no cache, no hysteresis); its image is a pure function of the frame.

**Distance-split PCSS.** A single PCSS cascade cannot render a far occluder's penumbra: the gnomon ridge at 10 deg (576 m away) needs a 2.7 m half-width penumbra, 43 texels of cascade 0 at 0.0625 m. So each cascade only counts occluders in its own distance segment along the sun ray: cascade 0 those within D0 = max_kernel x texel_0 / tan(r_sun) (16 texels of penumbra half-width), cascade 1 those beyond D0, and V = min of the two (Decision 1's minimum rule, now inside the cascade term too). Each segment's blocker search averages only its own blockers, so a near blocker never shrinks a far penumbra. PCF taps are point-symmetric pairs (t, -t) of a Vogel disc weighted by the limb-darkened profile (symmetry puts the kernel's 50% point exactly on a straight edge through its centre; a plain Vogel spiral was lopsided by up to 1.1 cm at the 10 deg gnomon tip), each tap a bilinear receiver-plane comparison, so a straight edge gives the analytic disc fraction.

**Contact.** Rays over min(2 m, 40 px x footprint) in `vis.depth` with a thin-occluder test (thickness 0.005 m + 0.02 per metre marched + 2 pixel footprints). HistoryFree traces 16 limb-weighted rays (symmetric pairs of the PCF table) and averages them; Live traces one ray per pixel, its disc tap picked by a second blue-noise jitter.

**Shader rule: no `continue`.** A for-loop containing `continue` hung the L40S (Slang 2026.23.1 to SPIR-V to naga 31 to the driver) in `horizon_vis`, even with zero iterations, and in the caster cull. The GLSL Slang emits is correct. Every loop in this layer is written without `continue`.

**Horizon term.** Reads `light.horizon_pages` through `HorizonPageDesc` descriptors (origin, axes, up, north, texel size, slot; finest first). This stands in for terrain-0009's page table: when terrain publishes one, the descriptor loop becomes a table lookup. Bilinear over texels, linear in azimuth, then the exact limb-darkened disc fraction above the horizon (the same table as `horizon::disc_visible_fraction`).

**Cloud term.** Input `clouds.sun_transmittance` (ADR 0037: R16Float, sun-space map placed by `SunFrame::cloud`), a 1 x 1 map of 1 when clouds are off, multiplies. Published by `clouds.shadow` since clouds-0016.

**Resolved scale.** max(pixel footprint, 2 cascade texels) inside a cascade, 4 horizon texels where only a horizon page covers the point, 65,504 m (f16 max) where nothing covers it.

**Results (2026-12-11, L40S pod at 2,520 MHz, 1920x1080, `examples/sun-bench.rs`; full records in `experiments.jsonl`).** The scenes are stand-ins built inside this layer: `gnomon` (1 x 1 x 10 m pole, 100 m ridge on flat ground), `meadow-patch` (320^2 blades, 4 mm wide), `forest-edge` (firs and boulders), and two flight paths over procedural terrain with 64 m tree tiles (`stress`: frames 1300 to 2299 of a 1000 mph, 100 m path; `landing`: 600 frames from 1000 m to 1.7 m). The reference for `sun_vis_err` is a CPU ray cast with 256 limb-weighted disc samples on the same geometry (lighting-gi-0003, Mitsuba, is still open).

| Acceptance line | Measured | Verdict |
|---|---|---|
| `shadow_tip_err_px` <= 1 px, gnomon at 10/30/60 deg (max over 5 sub-texel alignments) | HistoryFree 1.48 / 0.78 / 0.52; Live 2.80 / 0.75 / 0.50 | **10 deg fails** (tip about 0.5 to 1 cm long across the light after symmetric taps; the cause is not found) |
| penumbra width within 20% of 0.0093 d where wider than 3 px | ridge ratio HF 0.99 / 0.965 / 1.008, Live 0.978 / 0.989 / 0.995 | pass |
| `sun_vis_err` <= 2%, `forest-edge` | edge 1.23% HF / 1.46% Live; edge-sun15 0.45% / 3.0%; edge-agl30 7.2% / 7.4% (0.52% with k0 = 4) | **partial**: 2 of 3 views pass in HF, 1 of 3 in Live |
| `sun_vis_err` <= 2%, `meadow-patch` | 62 / 41 / 59% HF (sun 20 standing, 60 standing, 20 close) | **fails** by 20x, see below |
| no double darkening where cascade and horizon overlap (within 0.02) | min rule never darkens below either term (product would add up to 0.25). Max abs(both - horizon) 0.052 at 30 deg, 0.011 at 60 deg; horizon MAE vs analytic 0.0005 to 0.001, cascade MAE 0.015 / 0.008 | **30 deg fails** the 0.02 gate as written: the gap is cascade error at a 30 m camera, not double darkening |
| `pass.lighting.sun` p99 <= 0.80 ms | `stress` 1000 frames: p50 0.241, p99 **0.250**, max 0.255 ms. `landing` 600 frames: p50 0.312, p99 **0.570**, max 0.802 ms. Clock p10 2,520 MHz, P0 throughout | pass (L40S, stand-in paths; reference machine not measured) |
| HistoryFree and Live; HistoryFree hash identical across runs | both modes implemented; `tests/sun_gpu.rs` hashes the HistoryFree planes from three fresh rigs (frames 7, 7, 1234) | pass |
| gallery of each term and the combined mask | `gallery/2026-12-11/840` to `843` | done |

**Meadow, why it fails.** The 4 mm blades are excluded from the cascades (Decision 1: no grass in shadow structures) and are below the resolved scale at a standing camera (3.1 cm at 1.7 m), so only contact shadows see them, and contact only sees blades visible to the camera. The reference has 36% fully shadowed and 45% penumbra pixels; the engine's mask has the right texture but not the right pixels. Per Decision 4 this sub-resolved-scale shadowing belongs to grass's statistical term (`light.resolved_scale` tells grass where to apply it), which does not exist yet. A near cascade containing grass (2048^2 over +-2 m is 2 mm texels, about 16k blades in reach) is the measurable next try; it contradicts S11's "no grass in shadow structures" and needs that amendment revisited first.

**Other costs.** Draws per frame: 1 cull dispatch, 1 full-screen draw, and per scissored piece a clear and a `draw_indirect` (3 to 5 regions per frame on the landing, each 1 to 4 pieces), about 8 to 20 commands, above the README's "at most 12" CPU line on some frames. Rig CPU time per frame was 0.84 ms p50 (landing) and 1.62 ms (stress), but that includes uploading about 100k caster candidates and recording and submitting the render-core graph; lighting's own planner and uniform writes were not timed separately, so the 0.15 ms CPU line is **not measured**. VRAM: 3 x 16.8 MB (D32 2048^2 layer array) plus caster lists (MAX_REGIONS x 2^18 u32).

**Cache error report (ADR 0010 Amendment 1, `lighting-gi/viscache_err`).** The cascades are a visibility cache keyed by sun direction (a redraw happens when the sun moves more than 1 texel at the cascade half-width, 0.0554 deg). Two measurements, Live mode, `examples/sun-bench.rs cache`:
- *Cache vs no cache* (the same Live frames with `CascadeDesc::cache = false`, both cascades redrawn in full every frame; 10 frames every 100 on `stress`, 6 on `landing`; suns 10/30/60 deg at az 135 and 25 deg at az 0 and 180): mean abs(dV) 0.00014 to 0.00080 (stress), 0.00033 to 0.0019 (landing); pixels with abs(dV) > 0.1: 0.03% to 0.14% (stress), 0.06% to 0.28% (landing); worst frame mean 0.0073.
- *Staleness bound* (cache built, sun rotated by 0.99 of the threshold so no redraw fires, compared with fresh cascades at the new sun): mean abs(dV) 0.019 / 0.026 (stress, sun 10 / 30 deg) and 0.011 / 0.010 (landing); pixels over 0.1: 6.2% / 8.4% (stress), 3.5% / 2.8% (landing). This is the worst case just before a redraw. The real Sun crosses the threshold every 13 s of sim time (0.0042 deg/s); far ridge shadows move about 1 m per km of occluder distance at that step, which is why the stale fraction is large on terrain. A 4x smaller threshold would cut the bound about 4x at one caster-sliced redraw every 3 s.

**Integration note for apps/stw** (for render-core-0010's owner; this task does not edit apps/stw).
1. apps/stw terrain is not in render-core's cluster pools and has no `vis.buffer`, so start with `LightingDesc { sun: Some(SunDesc { cascades: None, ..Default::default() }), .. }`. That runs contact, horizon and cloud terms only, reading `vis.depth` (normals from depth derivatives) and nothing else, and fits the empty `lighting.inputs` slot (stress cost with cascades was 0.25 ms; without them it is lower, not measured separately).
2. Each frame call `Lighting::write_sun(gpu, &SunFrame { camera, view_proj, sun_dir, angular_radius, height_above_ground, caster_count: 0, horizon_pages, cloud: None, frame_index, debug: SunDebugTerm::Combined })`. `sun_dir` and `angular_radius` come from `sun::key_body(&sky, camera_ecef)` (refracted, Moon fallback). `height_above_ground` from the app's CPU height query.
3. Terrain shadows at M2 come from the horizon term: generate pages with `horizon_gpu` (lighting-gi-0002) for resident terrain pages and pass one `HorizonPageDesc` per page, finest first (at most `max_horizon_descs`, default 64). Until terrain-0009 publishes height pages, the app can feed `horizon_gpu` from its own terrain tiles.
4. Consumers multiply direct sun radiance by `light.sun_vis` (R16Float, 0..1, already includes the cloud term) and read `light.resolved_scale` for statistical sub-scale shadowing.
5. Cascades (trees, rocks, any mesh caster) need casters in render-core's cluster pools and `cull.candidates`; then set `cascades: Some(CascadeDesc::default())` and `caster_count` to the candidate count. That is a render-core / terrain-0009 request, not something this layer can do.

## Local light (ADR 0115)

Three parts tie plants, stones and ground together at the scale of a tuft:

1. **`lighting.local`** (`src/local.rs`, `shaders/local_light.slang`), after the surface resolve. Per pixel 2 slices x 2 sides x 6 depth samples mark a 32-bit visibility mask (thin blades let light pass behind them), and the lit colour of each newly covered sector is one bounce. A 4 x 4 depth-aware mean follows, then the factor multiplies the ambient share of `color.hdr`. Reach 0.12 of the distance, 0.25 to 6 m, at most 160 px. Any pixel a blade touches counts as a plant, because the blade writes the depth there. Until 2026-12-25 only pixels more than half covered did, and every blade edge stood in the depth as a wall 25 cm thick (0.44 of the sky at the soil instead of 0.73).
2. **Contact rays** in `lighting.sun`: up to 240 px or 3 m, one step per 5 px, at most 48 steps. One ray per pixel over the sun's disc, so the penumbra widens with distance. A receiver lit from behind (a leaf with the sun on its far side) ignores hits near its own plane. In `lighting.local` a plant pixel ignores samples near its own leaf's plane too (a leaf is lit from both sides).
3. **`foliage_light.slang`** (include only): `foliage_sun(h, mu)`, `foliage_sky(h)` and `foliage_gain(omega, soil, h)`, the mean light at height h of a stand and the light scattered more than once. Fitted to `examples/canopy-ref.rs`.

**Contracts it relies on.** `grass.surface.b` = (1 - r) x the canopy's sun share; `light.sky_vis.y` = cloud transmittance, already multiplied into `w`; `color.hdr.a` between the resolve and `lighting.local` = ambient share of luminance, + 2 on plants (`lighting.local` sets it back to 1).

**Against Monte Carlo** (`tests/local_gpu.rs`, one run, RTX PRO 4500, 32 frames averaged, 24 steps instead of the live 6, 1,024 rays per point):

| Scene | Pass, mean rgb | Truth, mean rgb | Mean abs error |
|---|---|---|---|
| Gully, 45 degree walls, one lit red | 0.844 0.810 0.788 | 0.815 0.773 0.745 | 0.038 |
| Ground within 1.2 m of a lit ball | 0.892 0.830 0.789 | 0.919 0.858 0.817 | 0.028 |

The same test file holds a lone leaf in open sky: factor 0.999 (0.85 0.74 0.67 before leaves ignored their own plane).

**Who shades what in a stand** (`resolved_share_by_distance` and `tuft_foot_sky` in the same file, traced stands of 8 to 28 tufts per m2, 1080p at 60 degrees):

| Part of the shade | Drawn by | Why |
|---|---|---|
| Sun on blades and soil, near | contact rays, share `contact_share` = 1 up to 4.3 mm per pixel, 0.5 at 7.5, 0.3 at 13, 0.15 at 27 | on blades the rest stays with the mean `foliage_sun`; on the soil `tuft_foot` keeps its sun shade in full, because the rays miss blades hidden behind a full tuft's front ones |
| Sky on blades | `foliage_sky(h)` at every distance | the pass sees only the front blades and finds about a tenth of what the stand hides |
| Sky on the soil among tufts | `tuft_foot`: product over tufts of 1 - 0.20 exp(-l^2 / 1.2 r^2) | fitted, rms 0.08; mean sky 0.80, 0.65, 0.48 against 0.82, 0.69, 0.43 traced. Before: 0.89, 0.79, 0.67 |
| Sky at a trunk's foot | `root_sky` alone, the pass fades out there | both together were 10 to 17 % too dark |

**Limits.** Occluders off screen or hidden behind others are missed. Contact rays treat leaves as opaque. Part 1 is off by default: with the stand's shade counted once it moves grass, a gully and a cliff foot by 0 to 5 % (display linear) for about 0.5 ms, and the blind critic saw no difference in two pairs. `STW_LOCAL_LIGHT=1` turns it on.

**Cost.** Indicative only: p50 over 150 frames at 1920x1080 on an RTX 4090 shared with other jobs, not the reference machine and not an exclusive run.

| View | `lighting.sun` before | after | `lighting.local` (new) |
|---|---|---|---|
| owner | 0.313 ms | 0.447 | 0.415 |
| mid | 0.325 | 0.511 | 0.590 |
| low | 0.398 | 0.517 | 0.393 |
| air | 0.629 | 0.630 | 0.365 |
| ground (pitch -35, close) | none | 0.566 | 0.906 |

Near shrubs and conifer shoots write `trees_broadleaf.surface`, so `ambient_share` knows their split; far conifers carry their own shade and take none from the pass; snow uses the ground's split.

**Known gaps.** Shaded rock in gullies and at cliff feet is too blue: the light from sunlit land beyond 6 m is not this pass (ADR 0300, 0171). Soil under blades that contact rays do not resolve keeps the mean.

## Spike S11 (the riskiest choice)

[tasks/spikes/s11-sun-visibility-rt-vs-raster.md](../../tasks/spikes/s11-sun-visibility-rt-vs-raster.md): sun visibility from 1 km down to a grass blade on live-generated, wind-animated cluster geometry, **ray query vs two raster cascades plus contact shadows**, within 0.80 ms p99 including acceleration-structure maintenance at 447 m/s. It decides the upgrade path of Decision 1, and with it whether DDGI-style probes could ever share the same acceleration structures.

**Result (2026-12-11, [spikes/s11-shadows/README.md](../../spikes/s11-shadows/README.md)):** neither arm fits as specified.
- **Arm A (two cascades + PCSS + contact)**: 2.5 to 3.2 ms p99.
- **One cascade**: 1.5 to 2.0 ms p99, and much less accurate.
- **Arm B (wgpu ray query)**:
  - steady-state trace plus filter: 0.67 to 0.71 ms;
  - maintenance breaks the budget: TLAS CPU serialization 54 to 209 ms, posed grass BLAS 16 to 21 ms, AS memory 427 to 901 MB. B is rejected under wgpu 31.
- **Cached scrolling cascades (timing proxy)**: 0.33 to 0.40 ms p50, but full redraws (about 3 ms) set p99. M2 keeps raster with cached, time-sliced cascades.
- **Accuracy**: B's 4x4 error is 4 to 8x lower than A's. A's near-cascade texel is 0.020 d, not 0.009 d, and with the [near, 16 d] split that is 4.6 m at 228 m AGL. Fitting cascade 0 to the visible depth range is the follow-up.
- **Grass**: grass in the AS changed nothing visible (contact shadows are enough).

## Reference material for evaluation

- Timonen and Westerholm, "Scalable Height Field Self-Shadowing", CGF 29(2), 2010: https://diglib.eg.org/handle/10.2312/CGF.v29i2pp723-731 ; Snyder and Nowrouzezahrai, "Fast Soft Self-Shadowing on Dynamic Height Fields", EGSR 2008; Max, "Horizon mapping: shadows for bump-mapped surfaces", The Visual Computer 4, 1988.
- Jimenez, Wu, Pesce, Jarabo, "Practical Realtime Strategies for Accurate Indirect Occlusion" (GTAO, 0.5 ms on PS4 at 1080p): https://www.iryoku.com/downloads/Practical-Realtime-Strategies-for-Accurate-Indirect-Occlusion.pdf ; XeGTAO (MIT): https://github.com/GameTechDev/XeGTAO
- Oat and Sander, "Ambient Aperture Lighting", I3D 2007.
- Majercik et al., "Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields", JCGT 8(2), 2019: https://research.nvidia.com/publication/2019-05_dynamic-diffuse-global-illumination-ray-traced-irradiance-fields ; McGuire, GTC 2019 S9900 slides (1.0 ms diffuse on RTX 2080 Ti): https://developer.download.nvidia.com/video/gputechconf/gtc/2019/presentation/s9900-irradiance-fields-rtx-diffuse-global-illumination-for-local-and-cloud-graphics.pdf ; Majercik et al. 2021, "Scaling Probe-Based Real-Time Dynamic GI for Production", JCGT 10(2): https://jcgt.org/published/0010/02/01/paper.pdf
- Boisse et al., "GI-1.0: A Fast Scalable Two-Level Radiance Caching Scheme", 2023: https://arxiv.org/abs/2310.19855
- Ouyang et al., "ReSTIR GI: Path Resampling for Real-Time Path Tracing", HPG 2021 / CGF 40(8): https://research.nvidia.com/publication/2021-06_restir-gi-path-resampling-real-time-path-tracing
- Epic, Lumen performance guide (4 ms / 8 ms at 1080p): https://dev.epicgames.com/documentation/en-us/unreal-engine/lumen-performance-guide-for-unreal-engine ; Virtual shadow maps (16k virtual, 128^2 pages, clipmap to about 40 km, WPO invalidation): https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine
- NVIDIA RTX Mega Geometry and `VK_NV_cluster_acceleration_structure`: https://docs.vulkan.org/features/latest/features/proposals/VK_NV_cluster_acceleration_structure.html , https://developer.nvidia.com/blog/nvidia-rtx-mega-geometry-now-available-with-new-vulkan-samples ; DirectX clustered geometry and partitioned TLAS preview (2026-10-28): https://devblogs.microsoft.com/directx/clas-ptlas-preview/
- Heitz, "Understanding the Masking-Shadowing Function in Microfacet-Based BRDFs", JCGT 3(2), 2014; Olano and Baker, "LEAN Mapping", I3D 2010; Dupuy et al., "Linear Efficient Antialiased Displacement and Reflectance Mapping", SIGGRAPH Asia 2013 (statistical shadowing of omitted detail, Decision 4).
- Fernando, "Percentage-Closer Soft Shadows", SIGGRAPH 2005 sketch; Zhang et al., "Parallel-Split Shadow Maps", 2006 (cascades).
- Canham et al. 1990, Can. J. For. Res. 20: 620-631; Asner, Scurlock, Hicke 2003, Global Ecol. Biogeogr. 12: 191-205; Nilson 1971, Agric. Meteorol. 8; Ross 1981, *The Radiation Regime and Architecture of Plant Stands*; Jacquemoud and Ustin 2019, *Leaf Optical Properties* (Cambridge); Habel et al. 2007, real-time leaf translucency (research 02).
- Mitsuba 3 (Jakob et al. 2022): https://www.mitsuba-renderer.org ; FLIP (Andersson et al., HPG 2020).
- Spikes S1, S1b, S2, S7, S8 (measured numbers above); `wgpu-types-31.0.1/src/ray_tracing.rs` (refit unimplemented).

## Open questions

1. **Frame order.** Resolved: [ADR 0011](../../docs/decisions/0011-lighting-frame-order-and-light-inputs.md), accepted 2026-12-11; ARCHITECTURE.md section 6 now lists light inputs before material resolve.
2. **B0 to B1 sky irradiance.** `atmosphere.sky_sh9` is evaluated at the camera; across the orbital disc each ground point needs its own sky irradiance. Request to `atmosphere`: publish Bruneton's ground-irradiance texture E(r, mu_s) (64 x 16), already a by-product of the multiple-scattering precomputation.
3. **Forest-edge shadows at B1.** A fir stand edge casts a 112 m shadow at 15 deg sun, visible from 20 km, while its trees are not yet geometry. Options: add `ecology`'s expected canopy height, weighted by cover, to the heights the horizon pages are built from (porous canopies then shade too darkly), or a transmittance-weighted horizon. Measure with `forest-edge` viewed from 5 to 20 km.
4. **Leaf area density contract.** `canopy_transmittance` needs plant layers (not specced) to publish leaf area density per cell. Proposed when `grass` is specced.
5. **RT path.** Depends on S11. If RT wins only through `VK_NV_cluster_acceleration_structure`, that pass needs a `wgpu-hal` ADR (ADR 0001) and a fallback for non-NVIDIA GPUs (the raster path stays).
6. **Probe GI at M3.** Decided by `lighting.irradiance_err` in `cirque` and `forest-edge`, not by preference.
7. **Snow and bright playas** make terrain bounce large (albedo 0.8 vs 0.15). Whether the camera-local mean ground radiance in `sky_irradiance` is enough near snowfields: check in `cirque` with a snowfield; if not, store mean radiance per horizon sector.
8. **Wind in shadows.** Blades sway by centimetres; cascades rasterize the animated pose, contact shadows see it in depth, but an RT BLAS might use the rest pose beyond some distance. S11 measures the visibility error that causes.
9. **VR** (later) doubles pixels; every per-pixel line here scales with it, horizon pages do not.

## Log

- 2026-12-10: spec written (claude-agent-light). Decisions: sun visibility split along the shadow ray (horizon maps far, 2 raster cascades mid, contact shadows near, statistical below the resolved scale; minimum for opaque terms, product for clouds); one GTAO horizon integral fed by screen and horizon-map horizons for sky light; no probe GI at M2 (0.30 ms held); light inputs before material resolve; history-free mode for golden frames; Mitsuba 3 reference. Found: wgpu 31 has no BLAS refit and CPU-side TLAS instances; the driver exposes `VK_NV_cluster_acceleration_structure`. Spike S11 and tasks 0002 to 0008 created. M0 to M1.
- 2026-12-11: lighting-gi-0006 (claude-agent-light2): crate `stw-lighting-gi` with the contract resources, Slang module `lighting` (bind group 1), `LightingMode`, `seed4` sample sequences (layer id `0x4C47`, provisional until a layer table exists) and a build-time void-and-cluster 64 x 64 blue noise (low-frequency energy 1.4e-5 vs 4.6e-2 for white noise), a float-atomic guard (Slang source and SPIR-V), and stub passes. ADR 0011 (Proposed) moves light inputs before material resolve. render-core's v0 graph reports a cycle for a read-only `lighting.reflect`; the interim fix declares `color.hdr` read-write and the ADR asks render-core for `add_order`.
- 2026-12-11: `procgen-core-0010` (claude-agent-ids): `samples::LIGHTING_LAYER_ID` now comes from procgen-core's layer id table, 21 instead of the provisional 0x4C47, so every sample sequence changed (no stored golden existed). Tests pass (10 lib, 5 GPU).
- 2026-12-11: spike S11 (claude-agent-light2), see the S11 result above and [spikes/s11-shadows/README.md](../../spikes/s11-shadows/README.md). Decision 1 is unchanged in shape (raster for M2, ray query later), with three amendments proposed and not yet applied to the decision text: cached scrolling cascades with quantized extents and time-sliced full redraws; cascade 0 fitted to the visible depth range rather than [near, 16 d]; no grass in any shadow structure. Ray query is reopened only by an ADR once wgpu has BLAS refit and GPU-written TLAS instances, or once a second consumer shares the structures. `VK_NV_cluster_acceleration_structure` works through `wgpu-hal` (46 B per triangle), but it needs a raw-Vulkan pass and an ADR. 12 experiment lines in `experiments.jsonl`.
- 2026-12-11: lighting-gi-0002 (claude-agent-horizon), see "Horizon pages" above. `horizon_ref` (f64, tested on a cone and a sphere cap), GPU `cs_horizon` with a stand-in page pool, bench `horizon-bench`. `lighting.horizon_err_deg` p99 0.005 to 0.215 deg at 10^4 texels, every level L9 to L23 passes; sun-disc visibility mean error at most 0.053 (L14, 2 deg sun), dominated by 16-sector azimuth interpolation; generation 2.11 ms per L23 page, 0.49 ms per frame mean on the Dive, 4.9x over the 0.10 ms budget. Contract requests added under Inputs. Task to review; the cost gap is open.
- 2026-12-11: docs consistency (claude-agent-docs, no code): S11's three amendments applied to the Decision 1 text (cached, time-sliced cascades; cascade 0 fitted to visible depths, measured texel 0.020 d; no grass in shadow structures; ray query post-M2); the 0.80 ms risk bullet now carries S11's measured costs; ADR 0011 shown as accepted.
- 2026-12-11: lighting-gi-0004 (claude-agent-light3), see "Sun visibility" above. `lighting.sun` implemented: two cached raster cascades (CPU-pose fit, toroidal scroll, caster-sliced time-sliced redraws), distance-split PCSS with symmetric limb-weighted taps, thin-occluder contact rays, horizon and cloud terms, `light.resolved_scale`, HistoryFree and Live. On the L40S: `lighting.sun` p99 0.250 ms (stress) and 0.570 ms (landing), within 0.80. Gnomon penumbra passes at all elevations and the tip at 30 and 60 deg; the 10 deg tip (1.48 px) fails. `sun_vis_err`: forest-edge 2 of 3 views pass, meadow fails at 41% to 62% (sub-resolved-scale blades). Cascade cache error vs no cache at most 0.28% of pixels over 0.1; staleness bound up to 8.4%. Found: `continue` inside loops hangs the L40S through Slang to naga, so the layer's shaders use no `continue`. Maturity stays M1: acceptance is not fully met.
- 2026-12-11: lighting-gi-0010 (claude-agent-rock1), distant terrain light for vv014. (1) Diagnosis: at 5 km Olympus sits in the L17 horizon ring (76 m texels, r_h 305 m), so casters within 305 m were ignored and cascades are off in apps/stw (terrain is not in the cluster pools); sky light was unoccluded. (2) `lighting.sun` near-terrain term: a geometric march (24 steps, blue-noise jittered) toward the sun over lighting-gi-0002's data page pool from one data cell to 4.4 page texels, on the finest resident level at most 4 below the page level whose cell is at least one pixel footprint; bilinear heights; a step above its data page's maximum (all 68 x 68 samples, now in the pool's dir buffer) jumps to the page exit; combined with the page horizon by max of angles. The app (src/horizon.rs) plans those data pages from a 32 x 20 CPU ray grid. (3) `light.sky_vis` from the same horizons (16 far sectors, near march in 8 azimuths), closed-form GTAO slice integral; `w` carries the occluders' mean sun cosine (interim, until lighting-gi-0005's specular cone) for the app's bounce term; the `lighting.sky` stub is skipped when `SunParams::sky_from_horizon`. At the photo's sun (az 282.8, el 21.3) nearly behind the guessed camera, cast shadows are hidden and the near term changes nothing; cross-lit it draws rib shadows (gallery 1050, 1051). Cost on the L40S (exclusive, 2,520 MHz, 1920x1285): 0.173 ms before, 0.358 with near shadows, 0.983 with near shadows and sky. Profile-only (`--stand`). Next: cache near horizon pages (sun-independent) to replace the per-pixel sky march.
- 2026-12-12: lighting-gi-0011 (claude-agent-rock1): the near-terrain page plan hitched the live app (45 to 47 ms of CPU every 15th frame in spin.txt, terrain near-eye misses after). Now amortised: 4 CPU rays per frame on a 24 x 15 grid, the plan swapped in when complete (90 frames), rays cut at 40 km with 5% steps, data page uploads capped at 48 per frame. spin.txt on the L40S: `horizon.update` max 1.71 ms, p99 1.27, no frame over 2 ms; near-eye misses only at startup; vv014 unchanged (mean absolute difference 0.14 of 255). A worker thread would need terrain's `PageStore` shared (terrain contract); not needed for the gate.
- 2026-12-12: lighting-gi-0010 (claude-agent-terrain5, takeover from rock1): view-targeted horizon pages (`apps/stw/src/horizon.rs`). The near-terrain plan rays also request, at each visible hit, the horizon page up to 3 levels finer than the clipmap there (texel at least 8 pixel footprints, at most L21 and 40 pages, nearest first). Content is a function of the page address and the measured data alone; only residency follows the view. Every page fades in over 30 frames after generation and out over 30 after it is last wanted (`HorizonPageDesc::fade`, against the next coarser page: far horizons blended in visibility, one near march), and a missing page falls back to the coarser one. Target pages take the near march from the clipmap page under them (`near_from_coarser`), so the near term and its data plan are exactly main's. The per-pixel 8 x 8 near sky march is off by default in the app (`STW_SKY_NEAR_STEPS=8` restores it): at vv014 (solved pose, L40S exclusive, 2505 MHz) `lighting.sun` p50 1.171 -> 0.612 ms (p99 1.189 -> 0.635), sky visibility error against the march 0.39 codes mean, p99 5, 0.28% over 8 codes (clipmap pages alone: 0.75, 9, 1.19%). p95/p5 12.24 -> 12.27 (photo 33.47), shade-mask IoU 0.2465 -> 0.2474: cast shadows at 5 km come from the near march, which is unchanged. Memory +4 MB (96 -> 128 generated pages); page jobs p50 1.55 ms, max 4.7 ms on the frame that runs one (pre-existing per-job cost; time-slicing it is the next item for p99). Pops: a static view with targets arriving has block steps p99 1.3 levels (hard switch 1.8); single-frame steps of 13 to 19 levels in 1 to 3 of 1,500 blocks remain in both fade and hard runs and also happen before any target page exists, so they are not level switches (open). Dead ends in experiments.jsonl: per-pixel blend and dither (+0.44 ms from warp divergence), frame alternation (flicker), near march at the target level (pops at fade end). Gallery 1111.
- 2026-12-12: lighting-gi-0010 follow-up (claude-agent-terrain5), horizon page jobs split over frames.
  - **Rows did not work:** a page job is latency-bound (each thread marches serially), so splitting by texel rows did not help. A quarter of the rows cost 1.45 ms against 1.9 ms for the whole page.
  - **March levels did:** jobs now split by march level instead (`HorizonGpu::dispatch_page_levels`). Each frame runs 4 levels on top of the horizons the earlier levels stored, so a page takes about 4 frames at L19, and the result is the same quantized maximum. Stills with 4 levels per frame and with whole pages differ by at most 3 codes. `STW_HZ_LEVELS=64` gives whole pages.
  - **Spin timing** (`spin.txt`, L40S, exclusive lock, unpaced), against main (no targets, per-pixel sky march):

    | Measure (p99) | Main | Now | Whole-page jobs |
    |---|---|---|---|
    | `lighting.horizon` | none generated | 0.94 to 1.07 ms | 1.44 to 1.61 ms |
    | `lighting.sun` plus `lighting.horizon` | 1.59 to 1.71 ms | 1.11 to 1.59 ms | |
    | GPU frame | 4.68 to 4.97 ms | 4.01 to 4.06 ms | |
    | Wall frame | 18 ms | 18 ms | |

  - **The spin hitch is not ours:** the wall-frame p99 is the same with and without the targets, so it comes from somewhere else.
  - **Budget:** ADR 0019 amendment 1 (Proposed). The single-frame steps go to lighting-gi-0013. `tools/block_steps.py` prints per-frame block steps from a recorded still view.
- 2026-12-12: render-core-0013 (claude-agent-clouds15). `sun_vis.slang` no longer has function-scope arrays: 16 horizons as `Horizon16` (four float4), `sector_cs()` instead of the `SECTOR_CS` table, and float4 for `lit` and the near-march horizons. lighting.sun on the L40S went from 0.310 to 0.238 ms at the owner view and from 0.443 to 0.357 ms at vv014. The image is bit-identical.
- 2026-12-12: lighting-gi-0014 (claude-agent-shadow1), "mountain shadows feel off or not sharp enough" (owner view, 15:00, 19:45, 20:30 MDT). Reference: `examples/shadow-ref.rs`, a CPU ray cast of terrain's data heights (lidar where present, to 60 km) toward the 0.53 deg limb-darkened disc, footprint-filtered, at the receivers of the engine's own depth (`STW_DUMP_LIGHT` in apps/stw); `tools/shadow_cmp.py` compares. Findings, owner view, sun-facing range pixels:
  - **Edges are not soft.** 10-90% edge width 0.32 px (engine) vs 0.08 px (reference); every engine shadow lies inside a reference shadow (false shadow 0.04%). Penumbra is not the complaint.
  - **Half the cast shadow is missing.** Shadow amount mean(1 - V): 20:30 reference 4.85%, main 2.36%; 19:45 3.43% vs 1.38%; 15:00 0.31% vs 0.01% (almost no cast shadow on the range at 15:00 in reality either).
  - **Stills before this were worse:** horizon pages finish at frame 234, so `--warm 90` stills (every earlier owner-view still) show 19% of the reference shadow; bench/mountains renders use `--warm 64`.
  - **Attribution (CPU variants):** 16 sectors lose nothing (+0.8% shadow), area-mean far heights lose 0.1%; the representation (texel observers, footprint data levels) caps the ratio at 0.69 to 0.72. Engine knobs: near march off 0.20, near steps, range and finer near data do nothing (0.47 to 0.52), a denser plan grid 0.535, finer view-targeted pages 0.56 to 0.63.
  - **Relief at range is not flattened by prefiltering:** terrain.normal n.l against the data footprint normal correlates 0.93 to 0.96 with 0.89 to 0.94 of its spread; footprint vs 16 fine samples differs by under 15% in spread.
  - **Shade fill:** sky/sun irradiance (green) 0.10 at 15:00, 0.10 at 19:45, 0.16 at 20:30, within the clear-sky range above.
  - **Change kept:** view-targeted pages at texel >= 2 footprints (was 8), up to 4 levels finer (was 3), 48 pages (was 40), 3 march levels per frame (was 4, keeps the job cost). Ratio 0.49 to 0.61 (20:30) and 0.40 to 0.51 (19:45). L40S exclusive: `lighting.horizon` p99 1.83 ms vs 1.92 (4 levels a frame would be 3.95), `lighting.sun` p50 0.35 vs 0.34 ms; pages converge at frame 393 vs 234. vv001, vv009, vv014 within noise; orbit 6/6. Gallery 1470 to 1473.
- 2026-12-11: lighting-gi-0009 (claude-agent-light4), see "Horizon sweep" above. Horizon pages by parallel sweep lines per sector plus a 16-cell per-texel near field, sliced by sector pairs; accuracy within 0.007 deg of 0002 at every level (better at L14 to L23). One-pair slice 0.03 to 0.08 ms on the 4070 SUPER; app `lighting.horizon` p99 0.623 to 0.088 ms on the L40S with finer pages (L21). 4070 SUPER bench replay p99 0.22 to 0.27 ms (spikes), so the gate is met on the L40S only. Maturity stays M1.
- 2026-12-24: light-01 (swarm light). Cloud shadow on grass was near black because the canopy exported no sun share. `grass.surface` b is now (1 - r) x the canopy's sun share; `light.sky_vis` y is the cloud transmittance (1 on sky pixels) and w includes it; the trees' sunlit-ground bounce follows the cloud.
- 2026-12-24: light-03 (swarm light, lighting-gi-0016). Sweep horizon pages in screen order: vv014 has its settled cast shadow after 120 frames (mean sun visibility 0.948, the old build's value at 440 frames; 0.991 at 120 before), the owner pose within 5% by frame 80 to 100 (393 logged before). Settled stills do not change. `STW_HZ_SWEEP=0` gives the per-texel kernel, `STW_HZ_PAGES` pages per frame. GPU cost not timed here.

### 2026-12-13. Streamed shadow continuity

Grove 91 had 1,029 pixels changing by more than eight gray levels on
one frame inside a fixed 52,500 pixel ridge patch. Turning off local
marching reduced the peak to one. Fixing sample phase and splitting
the two horizon endpoints alone gave 1,034. Height upload blending alone
gave 372. Combining arrival blending and separate outgoing visibility
gave five in 96, with local shadows enabled. See ADR 0059 and the
ridge replay under layers/weather/front. This covers the first four
seconds from a single observer. Reset and long flight tests remain.

### 2026-12-24. Local light (swarm lane gi, ADR 0115)

See "Local light". Same-pod before and after (RTX 4090, base f1fabe8b, lane f468bd66), blind critic: `mid` new clearly, `owner` new modestly, `low` tie. The first version blackened broad leaves (0.13 to 0.31 of their former light). The contact ray was suspected first and was innocent; the plant branch of `lighting.local` let a leaf hide its own sky. Attempts in `experiments.jsonl`.

### 2026-12-24, sunset by height (time-slider-0006, ADR 0108, swarm night)

`light.sun_vis`, `light.sky_vis.y` and `.w` carry the visible share of the setting sun at the pixel's height (`Lighting::set_sunset`, 16 heights). It is 1 while the sun is above 0.5 deg. `body_view` gives the shadow maps the body that lights the frame: between sun -0.83 and -6 deg they used the Moon while the Sun was the light.
- 2026-12-25: one-light (swarm one-light, ADR 0145 Proposed). `shaders/one_light.slang` holds the light all surfaces at a point share; `light.sky_vis.x` is the sky a level receiver sees over the terrain. Plants and water in gorges no longer take the open sky (canyon creek view: 83% of pixels changed by over 8 codes, foam no longer glows). Measured and small: water's sun colour, plants' sun by height, and contact shadow times tree map (0.3% of pixels at most, so the product stays). Numbers in `experiments.jsonl`.

### 2026-12-25. Shade in a stand counted once (swarm lane gi)

The dark meadow came from `lighting.local` itself: blade edges stood in the depth as walls. See "Who shades what in a stand" and `experiments.jsonl` (task gi-02). Corrected, the pass adds 0 to 5 % and is off by default; the refitted grass, soil and duff shade stays on without it. A gully view with clouds on is no A/B: the cloud shadow moves between two poses of one run. The first pose of a run is no A/B either: exposure had not settled (8 and 19 % apart in two runs of one program). Motion: the pass adds no shimmer (25.0 against 24.9). Blind critic on the shipped set: 4 of 4 for the new picture. Open: a picture of the tree joined with dce250f4, conifers close up, an exclusive timing.
