# Layer: Materials (`materials`)

**Maturity:** M1 (Specced)
**Bands:** B2-B6 (surface detail from about 10 km down, where one pixel drops below the 4.2 to 500 m cells of the measured albedo; BRDFs at every band the surfaces are seen from)
**Depends on:** `procgen-core` (3D noise `gnoise3`, seeds, ADR 0009), `core-coords` (camera, precision), `planet-shape` (local frames), `render-core` (frame graph, `vis.depth`, later `vis.material_id`), `terrain` (surface and measured base albedo), `terrain-micro` (grain surface, normal and lithology), `lighting-gi` (light inputs, ADR 0011); later `geology` (lithology per place) and `soil` (soil class, moisture)
**Depended on by:** material resolve (today `apps/stw`'s `app.surface_resolve`), `terrain`, `terrain-micro`, `soil`, `geology`, `snow-ice`, every plant layer (bark, leaf and blade surfaces), `bench` (white furnace, flat-surface metric)

## Purpose

`materials` owns **how surfaces reflect light and what they look like below the scale of the data and the geometry**. Two parts:

1. **BRDF library**: the reflectance models every opaque surface is shaded with (rough diffuse rock and soil with an opposition lobe, dielectric specular, later leaf and bark translucency, wet surfaces), each with an energy test.
2. **Surface detail system** (AGENTS.md hard rule 9, ADR 0018): material functions that turn (planet-fixed position, surface normal, material id, pixel footprint) into prefiltered **albedo variation, micro-relief normal and roughness**, so that nothing visible is a flat colour on a flat facet, at every distance, without shimmer or pops and without changing the mean colour the coarser levels show.

It is **not** responsible for: which material is where (`geology`, `soil`, `ecology` publish ids and parameters), geometry and its relief above the pixel (`terrain`, `terrain-micro`, plant layers), the measured mean albedo of a place (`terrain`'s albedo pages from MODIS and ecology, terrain-0011), light and shadows (`lighting-gi`), aerial perspective (`atmosphere`), lichen and moss as organisms (`moss-lichen`; materials draws their optical effect once that layer publishes cover).

## What reality looks like

Ground on The Dive's final 1 km is talus, soil and outcrop of the Big Cottonwood Formation (shale, siltstone, quartzite) above the Twin Peaks valley ([terrain-micro README](../terrain-micro/README.md), S10's Broads Fork site).

- **Albedo between rocks.** The four lithologies on the summit talus have Munsell values 4 to 7 (10R 4/2 siltstone, 5Y 5/2 shale, 5B 5/1 siltstone, 10YR 7/2 quartzite; terrain-micro from Macrostrat and S10). Munsell value V maps to luminous reflectance Y of 11.7% (V 4), 19.3% (V 5) and 42.0% (V 7) (Munsell renotation, Newhall, Nickerson and Judd 1943, JOSA 33:385; ASTM D1535 polynomial, computed): a **3.6x range** between neighbouring blocks. S10 weathers them to value x0.8.
- **Albedo of the ground as a whole.** Measured mean of the drawn talus (terrain-micro tables): linear sRGB (0.203, 0.183, 0.165). Fitted MODIS albedo of the `barren` community in the area of interest (terrain-0011): (0.200, 0.167, 0.108); soil A horizon 10YR 5/3, albedo 0.23 (Post et al. 2000, SSSAJ 64:1027, via terrain-micro). These are the **means the detail must preserve**.
- **Albedo inside a rock.** Crystalline and clastic rock is a mixture of light (quartz, feldspar) and dark (biotite, hornblende, oxides) grains at 0.1 to 5 mm, plus banding at mm to cm in fine sediments (Sneed and Folk 1958 for form; grain scale UNVERIFIED for these formations, to be measured on the talus reference photos). Exposed faces carry a weathering rind and iron or manganese coatings (rock varnish, Dorn and Oberlander 1981, Science 213:1245) that darken and redden them over mm to cm; fresh fracture faces are lighter. Crustose lichen covers an estimated 10 to 30% of stable talus faces (terrain-micro uses 18%, UNVERIFIED).
- **Relief below the geometry.** Natural rock surfaces are self-affine over at least five decades: Hurst exponent H 0.5 to 0.8 from about 10 um to 1 m (Brown and Scholz 1985, JGR 90(B14):12575); fault surfaces H about 0.6 along and 0.8 across slip over nine decades (Candela et al. 2012, JGR 117:B08409). On the Wasatch's own 0.5 m lidar, steep and alpine terrain follows one power law with H about 1 from 1 to 256 m and a median slope of 35 to 36 degrees at every scale from 0.5 to 32 m ([research 05](../../docs/research/05-wasatch-roughness-spectrum.md), terrain-0007). Self-affinity means a surface viewed at any footprint still shows slope variation at the pixel scale: for H between 0.5 and 1, RMS slope at wavelength lambda scales as lambda^(H-1), so it does **not** vanish as the camera approaches. A flat facet at any distance is wrong.
- **Reflectance shape.** Dry rock and soil are rough diffuse reflectors with a backscatter (opposition) peak from shadow hiding between grains (Hapke 1986, Icarus 67:264); the specular part of a dielectric with n of about 1.5 is F0 = ((n - 1)/(n + 1))^2 = 0.04 (computed). Wet surfaces darken because light is trapped by total internal reflection in the water film and grain pores; the albedo drops by up to about half (Lekner and Dorf 1988, Applied Optics 27:1278).
- **Scales on screen.** At 1920x1080 and 60 degrees vertical field of view a pixel at the screen centre subtends 2 tan(30 deg) / 1080 = 1.07 mrad (computed): 1.07 m at 1 km, 1.07 cm at 10 m, 1.07 mm at 1 m, 0.26 mm at the Dive's last camera (0.24 m above the talus). The measured albedo pages are 500 m (MODIS) or 4.2 m (area of interest) per cell, so without detail a single ground colour spans 50 to 5,000 px at 1 km and nearly the whole screen below 100 m (gallery: the `materials-before` sheet of 2026-12-11).

## Representation per scale band

| Band | Representation | Source (data / procedural) | Handoff to next band |
|---|---|---|---|
| B0-B1 (above 10 km) | Terrain's measured albedo is the colour; materials supplies only the BRDF (Lambert now, rough diffuse with opposition later) and, with materials-0004, the omitted-slope-variance term (LEAN) that keeps the far field from brightening (ADR 0010, S7's drift) | Data (MODIS, ecology) | Detail octaves start where their wavelength exceeds 2 px of footprint, never above the albedo data cell (4.2 m in the area of interest, 500 m elsewhere): below that the data is the mean, the detail is zero-mean |
| B2 (10 to 1 km) | Albedo variation octaves at 4 to 32 m (patches of rock, soil and scree), prefiltered by footprint | Procedural, planet-fixed 3D noise | Continuous: each octave fades in from 4 to 2 px of footprint; no switch |
| B3 (1 km to 100 m) | Same, plus micro-relief normal octaves below the terrain mesh (the mesh resolves relief to about 4 px; the normal octaves fill 1 to 8 px) | Procedural | Continuous |
| B4 (100 to 1 m) | Per material id: fractured rock (lithology colours, banding, weathering rind, stains), soil (crumbs, colour mottling), on terrain and on terrain-micro's grains, evaluated at the **rendered 3D point** (so block sides and cliffs are not stretched) | Procedural, conditioned on geology and soil | Continuous |
| B5 (1 m to 1 mm) | Mineral grain contrast, micro-relief to the 7.8 mm finest octave of `gnoise3` (2 lattice units); below it, the statistics of the omitted octaves (roughness, mean shading) | Procedural | Below 7.8 mm: statistics only (roughness and the LEAN term); sand grains as geometry belong to terrain-micro |
| B6 (below 1 mm) | BRDF parameters only (roughness, opposition lobe width) | Procedural / measured | None (bottom of the Dive's ground) |

## How detail is produced (normative)

1. **Fields.** Every material function is a sum of `procgen-core` 3D gradient-noise octaves (`gnoise3`, ADR 0009) at the pixel's planet-fixed point, with octave seeds from `LayerSeed(world, layer_id("materials"), version, 3)` and one stream per field (albedo, relief, stains). Formed on the GPU like terrain's: camera lattice point (integer units of 2^-8 m, f64 on the CPU) plus the pixel's camera-relative offset. Unlike terrain's height octaves, materials evaluate at the **rendered** point, not the base-surface point: a solid texture does not stretch on steep faces, and appearance does not feed back into geometry.
2. **Band limit by footprint.** Octave of cell size c gets weight `w = smoothstep(2, 4, c / f)` where f is the pixel footprint on the surface (pixel angle x distance / max(cos incidence, 0.2)). Octaves below 2 px are dropped; their **mean is exactly zero** (gradient noise), so albedo means are preserved by construction, and their slope variance enters roughness and the LEAN term.
3. **Mean preservation.** Albedo ratio = 1 + sum of weighted zero-mean octaves, clamped to [0.25, 2] (clamp hit rate reported). Normal perturbation darkens Lambert shading by about sigma^2 / 2 for an RMS detail slope sigma; the resolved slope variance is known per pixel from the octave amplitudes and weights, so the albedo ratio carries the compensation 1 / (1 - sigma^2 / 2). The measured albedo already includes the surface's roughness (the far field is the base, as in terrain-micro's tables).
4. **No state.** Outputs are pure functions of (camera, footprint, material id, seeds). Any cache (ADR 0018's page cache, a clipmap) must reproduce the analytic result within its filter error and may never show a frame that depends on cache history (ADR 0010 rule 7) unless the pop gate holds while it fills.
5. **Determinism.** Which octaves, ids and seeds: integer, bit-identical everywhere. Values: continuous, within 1e-4 of the CPU twin in albedo ratio and 1e-3 rad in normal (ADR rule 3).

## Inputs

- `vis.depth` (render-core): the surface drawn this frame; the pass rebuilds the camera-relative point and the depth-derivative normal from it.
- `terrain.normal` (terrain, terrain-0025, ADR 0028 Proposed): the normal terrain shaded with, the base normal under the detail where terrain drew (the depth normal showed terrain's level-32 faces at 2 cm; the resolve divides by the shade at this normal).
- `terrain_micro.surface` (optional): grain normal and displacement along the view ray; with it, detail is evaluated on the grain's surface. Contract request to `terrain-micro`: the hit grain's lithology id in a spare channel (materials-0005).
- `landcover::LandCover` (ecology, ADR 0103 Proposed): shrub cover, moisture, salt and steppe share per 35 m cell for the standing steppe. Today `load_cover` opens ecology's page file and the river bake itself; tasks ecology-0011 and materials-0011 end that.
- Per frame (CPU): camera (`core-coords`), camera lattice point (f64 to integer units), pixel angle, sun direction (for the shading-compensation term only).
- Later: `vis.material_id` (render-core, ARCHITECTURE section 6), `geology` lithology and `soil` class per map cell, `moss-lichen` cover.

## Outputs (contract)

GPU, from one pass `materials.detail` (compute, reads `vis.depth` and optionally `terrain_micro.surface`):

```text
materials.albedo   Rgba16Float  rgb: albedo ratio (multiply the base albedo by it); mean 1 over any
                                     footprint by construction (rule 3 above)
                                a:   roughness (GGX alpha) including the omitted octaves' slope variance
materials.normal   Rgba16Float  xyz: shading normal, ECEF axes, unit (base normal plus detail)
                                w:   1 where detail was evaluated, 0 where not (sky, beyond the coarsest
                                     octave): keep the base shading there
```

Slang module `materials.slang` (include path of the crate) with `mat_eval(MatPoint p, float footprint_m, uint material) -> MatSample { float3 albedo_ratio; float3 slope; float roughness; }`, so a layer that shades in its own pass (plants, snow) calls the same function. CPU twin `stw_materials::eval` (f64) for tests and placement.

Guarantees:
1. Area mean of the albedo ratio over any footprint is 1 within 1% (sampled test, 4,096 points per footprint octave).
2. Outputs are continuous in the camera: no output depends on history, so the pop gate (ADR 0010, 1e-4) holds by construction for the analytic path and is measured for any cache.
3. GPU within the tolerances of rule 5 of the CPU twin.

### Shared shader and Rust module: `veg_aggregate` (ADR 0118, Proposed)

`shaders/include/veg_aggregate.slang` and its CPU twin `stw_materials::veg_aggregate` answer what a pixel holding many plants returns. No bindings; every name starts with `veg_` or `Veg`. List the file in the including crate's `build.rs`.

| Function | Gives |
|---|---|
| `veg_view(cover, form, v, l, n, up) -> VegView` | shares of the pixel (0 to 1): visible ground `gv`, its sunlit part `kg`, sunlit crown `crown_lit`; sky visibility of the visible ground `dg`; crown light terms `kc_dir`, `kc_tr` (per unit normal irradiance), `kc_sky`, `kc_fill`; `area`, the size of the light and dark pattern (m2) |
| `veg_surface_cover(cover, cos_slope)` | cover per sloped surface from map-view cover |
| `veg_unshadow`, `veg_terms`, `veg_pixel`, `veg_open_light` | reflectances without the satellite's noon shadow, then mean, lit and shaded colour |
| `veg_keep`, `veg_octave`, `veg_lit_share`, `veg_skyline` | contrast left after filtering, noise that keeps the mean, sky hidden above a ridge |

Inputs of `veg_view`: `cover` per unit of **sloped** surface (0 to 1), not map-view cover; `form` = crown radius, half height, height of the centre (m); unit vectors `v` to the camera, `l` to the sun, `n` ground normal, `up` vertical.

Used by: `trees-conifer/stand` (`stand_fractions` in the shader, `fractions` in Rust) and `shrubs` (far canopy). Both call `veg_view` only; the other functions have no caller outside this crate yet. Shrubs passes map-view cover on slopes, which is wrong: task shrubs-0009.

May not change alone: shader and Rust twin together (`tests/veg_aggregate.rs`, `gpu_matches_cpu`, worst difference below 4e-3), and the limits against ray traced crowns in the same file. A change to `veg_view` shifts the stand's reference table and the colour of far forest and thickets, so both users need a new look.

## Budgets

- **GPU time:** ADR 0017's frame plan gives "terrain, soil and rock materials" **0.3 ms** of the 1.5 ms material resolve below 1 km. ADR 0018 proposes 0.8 ms (0.5 lookup plus 0.3 bake) for a page cache; that needs an ADR 0017 amendment naming where the 0.5 comes from. The spike (materials-0002) measures both the cache and per-pixel evaluation; the budget line is set from its numbers, 0.3 ms if it fits.
- Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at e08097b9; (a) at 1e2b7bcb, (b) at 40c8a450), `materials.detail`: valley-trees 2.04 / 2.08 (a), vv009 1.71 / 1.73 (a), vv001 1.16 / 1.18, olympus-air 1.13 / 1.14, owner 0.55 / 0.56, Dive at 88 m 1.02 / 1.04, summit 0.42 / 0.42 (b). The RTX 4070 SUPER has not been timed on this build.
- **VRAM:** two Rgba16Float screen targets, 33 MB at 1080p; a page cache would add 128 to 256 MB (ADR 0018).
- **Disk:** none.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `materials/detail_ms_p99`: GPU time of the detail pass (plus cache bake if any), RTX 4070 SUPER, 1920x1080 | `dive-orbit-to-summit` frames 3400-5300 (D 56 m to 5 cm) and `stress-1000mph-100m` | 0.3 ms (0.8 if ADR 0017 is amended) | analytic 1.83 ms p99 (1.32 p50); page cache albedo-only 0.47 lookup + 0.09 bake, with analytic relief 0.85 + 0.09 (materials-0002, exclusive lock, desktop in use) |
| `materials/pop_luma` (ADR 0010, Amendment 1): share of pixels whose luma changes over 2 8-bit levels because of LOD or cache state alone | same paths, every 20th frame; for a cache, the same camera rendered before and after one frame of page arrivals | 1e-4 at p99 | analytic 1.5e-5 (max 1.45e-4, 1 frame of 95); page cache 7.0e-3 (fails); control without materials 1e-6 |
| `materials/mean_err`: 16x16 block mean display luma, detail on vs off (S7 method), physics of rule 3 | `dive-orbit-to-summit` frames 3400, 3800, 4230, 4500, 4700, 4900, 5100 | under 0.5 levels mean, 2 levels worst block | not measured |
| `materials/flat_share`: share of ground pixels whose 8 x 8 neighbourhood display luma has standard deviation under 1 level (the rule 9 detector) | same frames, ground pixels only | under 1% (photos of talus: to measure) | baseline to measure (expected near 100% at frames 4230 to 5100 without `--micro`) |
| `materials/white_furnace`: reflected energy of each BRDF under uniform unit illumination, albedo 1 | analytic sphere test, 64 x 64 directions | 1.00 within 1%, never above | not measured (materials-0003) |
| `materials/cpu_gpu_parity` and determinism hash of the outputs at fixed frames | 20,000 probe points; frames 3400 and 4700 rendered twice | rule 5 tolerances; hash identical run to run | CPU vs GPU 3.6e-7 (ratio), 1.3e-7 (slope) on 20,000 points; page hashes 3,897 of 3,897 identical across two runs (same GPU) |
| `materials/luma_cv`: per-block coefficient of variation of luma at 1 m and 0.3 m, against the held-out talus photos | `bench/references/ground-manifest.json` views | within the photos' interquartile range | not measured (materials-0006) |

## Reference material for evaluation

S10's licenced talus, oak litter and gravel-fan photos (`bench/references/ground-manifest.json`, held out, evaluation only). Munsell chips of the lithologies (above). Never used as textures.

## Open questions

1. **Cache or no cache (ADR 0018).** Measured in materials-0002 (see Spike result). The feedback cache fails the pop gate. Analytic evaluation passes it but costs 1.83 ms. Open: does a no-feedback clipmap for the coarse octaves plus analytic fine octaves fit 0.3 ms (0.8 with an ADR 0017 amendment) with pop under 1e-4?
2. **Material ids.** Until `vis.material_id`, `geology` and `soil` exist, one "talus regolith" material covers all ground. terrain-micro knows each grain's lithology; exporting it is the cheapest first id (materials-0005).
3. **How much albedo contrast inside a block?** Needs the talus photos measured (luma CV at 1 m and 0.3 m, materials-0006) before the lithology functions are tuned; until then amplitudes are UNVERIFIED estimates and labelled so.
4. **Finest octave.** `gnoise3`'s finest cell is 2 lattice units (7.8 mm). Detail below that (mineral grains at 0.1 to 5 mm) needs a finer lattice unit or a second noise with a local origin; only visible below about 2 m camera distance.
5. **Specular and wet rock.** The app shades Lambert only; roughness is published but unused until materials-0003 and a specular term in the resolve.

## Spike result (materials-0002, 2026-12-11)

`stw-materials` runs in `apps/stw` behind `--materials analytic|pvt` (off by default). It writes `materials.albedo` and `materials.normal`, and the resolve applies them through one hook in `app.slang`, `materials_detail(px, n, ratio)`, which ground and grass shading can both call. Timings are RTX 4070 SUPER, 1920x1080, `dive-orbit-to-summit` frames 3400 to 5300, exclusive `gpu-lock`, desktop in use, clocks logged at 2475 to 2850 MHz. Pop is measured as frame B against frame A: same camera, same frame index, LOD camera of the frame before, and one frame of cache bakes. The method's own control reads 1e-6.

| Variant | detail p99 | bake p99 | pop p99 | Deterministic |
|---|---|---|---|---|
| Analytic per pixel (13 albedo octaves, relief to 16 cells per footprint) | 1.83 ms | none | 1.5e-5 (passes) | by construction |
| Analytic, cost split | albedo about 0.9, relief about 0.1, fixed (depth normal, 2 writes) about 0.2 at p50 | | | |
| Page cache (ADR 0018): 14 levels, 64 px pages, 4096 atlas, LRU, 64 bakes per frame, relief analytic | 0.85 ms | 0.09 ms | 7.0e-3 (fails 70x) | pages yes after fix; frames no (history) |
| Page cache, albedo only | 0.47 ms | 0.09 ms | as above | as above |
| Page cache, 16 bakes per frame | 0.47 ms | 0.05 ms | 6.6e-3 | as above |
| Stress `stress-1000mph-100m-glo30`: analytic / cache | 1.11 / 0.52 ms | 0.07 ms | 4.3e-6 / 4.9e-4 | |

Findings:
- The cache's pops come from pages arriving and from levels switching while a fallback is shown. They depend on what was baked earlier, which breaks ADR 0010 rule 7 (LOD must be history-free).
- A bake budget of 16 instead of 64 halves the bake cost, but the backlog frames rise from 27 to 212 of 2000.
- The first bake was not address-pure: it placed texels relative to the camera, so only 2,263 of 3,852 pages matched between runs. Baking from the page's own f64 origin fixed it.
- The cache's plane parameterization smears on steep block faces (gallery 921, frame 4700, page-cache column).

Recommendation on ADR 0018: **change it.** Neither variant passes as it stands.
- The feedback-driven page cache fails the pop gate.
- The analytic path is 6x over 0.3 ms.
- Proposed design, still to prove:
  - **coarse albedo octaves** come from a camera-centred clipmap (toroidal, filled ahead of use, so it has no misses and no feedback);
  - **fine albedo octaves and the relief** stay analytic, the octaves only within about 3 levels of the footprint;
  - **block sides** are triplanar or evaluated analytically.

## Log

- 2026-12-11: materials-0002 spike (claude-agent-materials1): crate `stw-materials`, `--materials analytic|pvt` in `apps/stw`, pop, hash and parity tooling. Results and the ADR 0018 recommendation are under "Spike result". Experiments in `experiments.jsonl`.

- 2026-12-11: spec written (materials-0001, claude-agent-materials1). Follow-up tasks materials-0003 to 0007.
- 2026-12-12 (claude-agent-rock1, geology-0001): the first material function, `shaders/include/quartzite.slang` (`quartzite_eval`), called by geology's `geology.rock_material` pass (ADR 0025 decision 5). Its octave seeds come from `quartzite_seeds()` on the CPU, because computing them in the shader crashed the L40S driver's compiler. Lichen is drawn as part of the rock's optical mix (the end member is half lichen) until moss-lichen publishes cover. There is no CPU twin of the whole function yet: only the mask means are tested (`quartzite_mask_means`).
- 2026-12-12: materials-0008 (claude-agent-rock1): decoupled octaves for the quartzite (half-resolution coarse octaves, gradient reconstruction) measured a net loss at both thresholds (west stand 0.326 / 0.332 ms against 0.309 L40S). Per-term split and driver findings in `experiments.jsonl`. Follow-up spike materials-0009 (map-view bake with history-free residency; cheaper hash).

### 2026-12-12, geology-0012, Olympus candidate

Breaking both scales of quartzite steps removed the long stripes on shot 4700. Big Cottonwood repeat peak fell from 0.372 to 0.013 (geology/tools/bed_stripes.py), but crop display luma rose from 118 to 144. Unverified mean reflectance, shimmer, bed distribution and performance. See journal before adoption.

- 2026-12-12, materials-0010, b2c60398. The sharp threshold let a 4 m field stretched vertically by 4 dominate close rock shading. Keep those seeps soft, use shorter 1 m and 25 cm fields and resolve crust at 25 cm. Three lookups as before. Olympus frame 4700, crop and conditions in apps/stw/README.md, share with G > 1.04 R fell from 17.05% to 6.74%. Mean luma 112.75 to 114.23, high-frequency std 11.80 to 11.08. This is a visual hypothesis, not measured lichen cover. Affects all users of the quartzite function.

- 2026-12-24, valley-floor, ADR 0103 (Proposed). The valley floor beyond the blades is a standing canopy: `shaders/include/steppe.slang` marches the view ray through sagebrush and bunchgrass on cube-lattice cells instead of painting noise on ground seen at about 1 degree, which smeared about 60 times however well it was filtered. Densities are bytes baked by `src/steppe.rs` from ecology's `landcover.rs`, so which cell holds a plant is an integer decision. What it took: a second lattice turned by the 3-4-5 triangle (one lattice shows lanes), and one shared height grid for the feet and the slope test (per-pixel planes and depth reads both tore the plants into slices). `STW_STEPPE=0` turns it off. Attempts in `experiments.jsonl`.
- 2026-12-24, optics (ADR 0117). Measured reflectance and transmittance for 96 materials ([measured-optics.md](../../docs/research/measured-optics.md)), as constants in `measured.rs` and `measured.slang`; `bands_to_rgb` converts satellite bands to colour. Leaf error 18 / 19 / 9% before, 3.1 / 2.4 / 3.3% after, grey unchanged. The document also holds the audit of every layer's constants and the trace of the blue foliage at the photo poses. `QZ_BARE` and `QZ_LICHEN` still carry band values; only the older rock materials (`STW_QZ_WEATHERED` 0 and 1) read them.
- 2026-12-24 (scout-needles): `shaders/include/foliage.slang`, one light model for leaves, needle shoots, blades and whole canopies, with CPU twin `src/foliage.rs` and a Monte Carlo truth (`examples/foliage-truth.rs`, 36 s). Sun rms error 3% for leaves, 11% for spruce shoots, 18% for upright blades. No layer calls it yet and no image or GPU time exists. Derivation, error tables, limits and call sites: `docs/research/foliage-light.md`.
- 2026-12-25, fu-steppe (follow-ups of ADR 0103, on valley-floor eadbef6f): audit-materials' three steppe fixes are ported onto the new march; plants change little by little with distance (noise octaves cross over, side heads shrink into the main one); the sagebrush hand-over fades by free hash bits and undrawn plants throw no shade; a skimming ray meets the nearest bush of both lattices (0.7% of grazing hits showed another one); plants come in whole by their own distance at `steppe_near`, where 18% of the bushes seen were cut tops of nearer ones. Largest change of one bush's outline in a 0.25% step of distance: 35% before, 4.5% after (`tests/steppe_shader.rs`, the shader as C++). Cost by count: about 1 gradient noise per pixel more, the same cells. No render and no GPU time yet. Open: `rise_at` misses narrow rises (hold-steppe); flower drifts beyond the blades are divided out with the grass canopy, because both share one coverage (`grass.surface` a).
