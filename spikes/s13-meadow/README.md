# Spike S13: a mountain meadow from 10 km to one blade

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s13-meadow-all-scales.md](../../tasks/spikes/s13-meadow-all-scales.md).

**Question:** can billions of grass blades in a Wasatch meadow be drawn from 10 km down to one blade (where S8's hero blade takes over), within budget, with no visible handoffs, correct shadows, translucency and wind, through both a camera and an eye observer?

## Results

**Where the numbers come from.** The GPU was shared by many agents during this spike (load average 30 to 56, about 15 jobs queued on `tools/gpu-lock`, several holding the exclusive lock for 30 minutes or more). GPU timing of the camera observer was taken (below). Accuracy work was done on the CPU Vulkan driver (lavapipe, no GPU lock needed): a **480 x 270 camera** with the reference at 240 x 135 and 4 spp (8 spp at 2 km and 10 km). The LOD rules scale with pixels per radian, so this is the chain of a 480-pixel-high camera (E0 ends 4x closer than at 1080p), not the 1080p chain. The CPU "eye" observer at 480 x 270 has 860 px/rad, close to the 1080p camera's 935, so it approximates the 1080p camera's LOD distances (with eye metrics).

**GPU time, camera observer, sun 45 deg, 1080p** (RTX 4070 SUPER, exclusive lock, heater, 1,165 of 1,200 frames at P0 and at least 2,500 MHz, median 2,820 MHz; load average 35 to 41, desktop in use):

| Band | p50 (ms) | p99 (ms) | Generation | Shadow map | Blade raster | E1 composite | Blades drawn (max) |
|---|---|---|---|---|---|---|---|
| 10 km to 2 km | 0.76 | 0.76 | 0.00 | 0.01 | 0.04 | 0.71 | 0 |
| 2 km to 300 m | 0.76 | 3.29 | 1.06 | 0.01 | 1.50 | 0.72 | 1.28 M |
| 300 to 50 m | 5.58 | 7.01 | 1.77 | 0.01 | 4.96 | 0.71 | 2.60 M |
| 50 to 5 m | 6.98 | 8.13 | 1.74 | 0.92 | 5.60 | 0.30 | 2.55 M |
| 5 to 0.5 m | 6.56 | 7.35 | 1.27 | 0.93 | 5.07 | 0.13 | 1.57 M |
| 0.5 to 0.1 m | 2.84 | 3.60 | 0.63 | 0.89 | 2.01 | 0.08 | 36 k |

Eye observer (same run conditions, 1,160 of 1,200 frames at full clock, median 2,835 MHz; 3.7x the pixels per radian, so blades are drawn 3.7x farther):

| Band | p50 (ms) | p99 (ms) | Generation | Shadow map | Blade raster | E1 composite | Blades drawn (max) |
|---|---|---|---|---|---|---|---|
| 10 km to 2 km | 0.94 | 1.15 | 0.20 | 0.01 | 0.05 | 0.89 | 0 |
| 2 km to 300 m | 3.04 | 10.86 | 4.26 | 0.01 | 5.90 | 0.90 | 8.49 M |
| 300 to 50 m | 12.32 | 15.51 | 5.29 | 0.01 | 10.01 | 0.65 | 9.13 M |
| 50 to 5 m | 9.31 | 11.14 | 2.73 | 0.95 | 8.43 | 0.09 | 3.13 M |
| 5 to 0.5 m | 4.52 | 6.31 | 1.74 | 0.96 | 3.62 | 0.08 | 129 k |
| 0.5 to 0.1 m | 3.31 | 3.43 | 1.66 | 0.93 | 0.86 | 0.07 | 1.4 k |

The eye draws up to 9.1 M blades (bucket capacity 8.6 M in total, so some frames are near the cap). Phase columns are p99. Against the proposed 2.0 ms grass slice: E1 alone fits (0.76 ms for a full screen of canopy). The blade bands fail by up to 4x; the cost is the raster of up to 2.6 M mostly 1-segment strips into 4x MSAA (sub-pixel triangles, exactly S1b's case for a compute rasterizer) and their generation. `--wmin 2` (blades thinned until 2 px wide instead of 1, camera): 2 km to 300 m p99 2.52 ms (3.29 at 1 px), 300 to 50 m 5.43 ms (7.01), 0.6 to 0.5x the blades; nearer bands not measured because the GPU dropped to about 1,440 MHz for most of that run (398 of 1,200 frames at full clock, so those frames were discarded). Its accuracy was not measured.

**LOD chain** (same blades, same structure tables at every level; nothing hand-tuned):
1. E0 blades, full set, 15 / 7 / 3 / 1-segment strips by projected length, 4096^2 shadow map below 4 m camera height (S8's hero blade takes over at 40 mm; this spike ends at 0.1 m with E0).
2. E0 thinned: pruning level k drawn to d0 x 2^(k+1), survivors widened by fade / F(d) so projected area and coverage C are kept in expectation.
3. E1 canopy-layer material: an 8-layer turbid-medium integral over measured K(omega), leaf area profile, per-layer normals, recollision, a two-scale anisotropic hotspot fit (J) and a measured sunlit correction; wind tilt through the bend node.
4. Beyond: ecology's far-field material would take E1's per-pixel result; not built here.

**Measured structure** (GPU, full mode, 50.8 s; CPU quick mode 1,100 s): 4,691 blades per m^2 and LAI 2.21 at density 1 (LAI 1.5 at the default density 0.68). Hotspot: l1 = 3.0 mm (about a blade width), l2 = 90 mm (tussock), weight 0.80, correlation across the sun azimuth 0.50 of the length along it: 2.5% rms error over 31 joint-gap measurements (one isotropic length: 8.5%). Sunlit fraction of blade surface vs the random-point model: 0.81 to 0.95 in the bottom layer, 0.94 to 1.04 in the second, 1.00 at the top (tussocks shade their own blades).

**Accuracy vs brute force, camera observer (CPU driver).** Sun a: 45 deg, side-front light. Sun b: 18 deg directly behind the camera (the hotspot is at the view centre far out).

| Distance | Drawn | Sun a: mean error / footprint step (levels) / E1 minus E0 (levels) | Sun b: mean error / step / E1 minus E0 |
|---|---|---|---|
| 10 km | E1 | -2.2% / -1.7 / - | -1.5% / -1.2 / - |
| 2 km | E1 | -1.3% / -1.2 / - | -1.7% / -1.3 / - |
| 300 m | E1 | -2.4% / -2.1 / - | -1.8% / -1.1 / - |
| 50 m | E1 + E0 | -2.2% / -1.7 / -3.9 | -2.5% / -1.7 / +6.2 |
| 5 m | E0 + E1 | -0.5% / -0.4 / -6.6 | +2.0% / +1.4 / -1.3 |
| 0.5 m | E0 | +3.0% / +1.9 / - | +5.2% / +3.1 / - |
| 0.1 m | E0 | +3.1% / +1.7 / - | +3.8% / +1.7 / - |

Eye observer, sun a (CPU, 480 x 270 at 1 arcmin per pixel, so 860 px/rad, close to the 1080p camera's LOD distances; errors as mean / footprint L* step): 10 km -1.3% / -0.2, 2 km -2.3% / -0.4, 300 m -4.4% / -0.7, 50 m -0.8% / -0.1 (E1 minus E0 in the blend band -0.5 L*, E1 3.4% darker), 5 m 0.0% / 0.0, 0.5 m +3.5% / +0.5, 0.1 m +4.7% / +0.8. Mean CIELAB dE of block means 0.8 to 2.6.

- The footprint step is the display value of 8 x 8-pixel block means (linear), engine minus reference. The pixel-mean display step reads 4 to 6 levels too bright for every image because a 4 spp reference is noisy and the tone curve is concave; that number measures reference noise, not the engine.
- Block p95 and max are dominated by reference noise at 4 spp (a 16 x 16 block holds 1,024 samples of a scene that is either sunlit blade or dark gap). They need the 128 spp GPU references.
- Split by region at 50 m (sun and sky): E0 +1.7% (E0 only), +3.2% (blend band); E1 -2.5%, -2.1%, -3.8% (beyond). Sun only: E0 +3.2% / +4.8%, E1 -2.7% / -2.5% / -4.2%. Both share J, the sunlit correction and the leaf BSDF; they differ in normals (exact vs 8 x 8 bins) and visibility (explicit vs modelled).

- Under sun b, E0 is too dark where it meets E1 (-6.4% in the 50 m blend band) and E1 too bright (+2.5%): the E0/E1 disagreement changes sign with the sun-view geometry.

**Against the ADR 0010 gates (CPU driver):** mean error per level <= 3%: passes from 10 km to 5 m for both suns, misses below 0.5 m (E0 +3.0 to +5.2%). Cumulative <= 2 levels: within 2.1 levels except sun b at 0.5 m (3.1). **Handoff <= 0.5 levels: fails** (E1 minus E0 in the blend band -3.9 and -6.6 levels under sun a, +6.2 and -1.3 under sun b). Worst block <= 8%: not measurable with 4 spp references.

**Popping** (S7 metric, re-render with the previous frame's LOD camera; CPU driver, 480 x 270, 300 frames): E1 bands (10 km to 300 m) mean 0.02 to 0.05 levels, pixels over 2 levels 3e-5 to 6e-5 at p99 (S7 gate 1e-4: pass). Blade bands (300 m to 0.5 m) mean 0.2 to 1.3 levels, worst frame 2.7, 12 to 17% of pixels over 2 levels (fail). The cause is the continuous widening of thinned blades, which flips MSAA samples of sub-pixel blades every frame; camera motion alone changes the same frames by 1.7 to 35 levels. Below 0.5 m nothing changes.

**Visual.** `gallery/2026-12-10/400-s13-ladder-a-cam-cpu-v2.jpg` and `400-s13-ladder-b-cam-cpu.jpg`: the levels agree in mean, but E1 is smooth and E0 carries per-pixel texture; at 50 m and 5 m the edge where E0 ends is visible as a change of texture more than of brightness.

## Design

One generator, three representations, one brute-force reference. All of them read the same functions in `src/common.wgsl`.

**Generator.** Every blade is addressed by an integer key (pruning level k, cell (ci, cj) at level k, slot n). Level-k cells are 0.125 m x 2^k. The slots of level k hold a share 2^-(k+1) of all blades (the coarsest, k = 6, holds 2^-6), so the blades kept beyond a distance are a nested, hash-ordered subset: a blade never changes identity, only whether it is drawn. A 2k-bit bijection (multiply by odd constants, xor-shift by k) maps slot residues to the 0.125 m sub-cells of a level-k cell, so every 0.125 m cell holds blades of every level and a ray caster can enumerate them locally. Survival is `hash < density(x) * clump(x) / 1.6`: density is a patch field (23 m and 7 m octaves), clump a 0.29 m tussock field. Each blade is a quadratic Bezier ribbon in a vertical plane (base angle half and tip angle 1.7 times the lean, so long blades arch and droop), width tapering as 1 - s^3. Wind adds a bend vector in the wind direction from a gust field advected at 4 m/s (13 m and 4.7 m octaves) plus a per-blade flutter; stiffer, shorter blades bend less. Optics are S8's hero blade (reflectance 0.040/0.095/0.038, transmittance 0.045/0.120/0.020, linear RGB) tinted per species and varied +-20% per blade, with a GGX cuticle lobe (alpha 0.35, n 1.5). Soil 0.11/0.09/0.07.

**E0, blades (near to about 30 to 230 m).** A compute pass enumerates, per pruning level, the level-k cells around the camera (cell culling by distance band, frustum and the E1-only region), then every slot: survival, then the level's fade and the kept fraction F(d), then frustum and screen-size bucket. Level k is drawn to R_k = d0 x 2^(k+1) and fades out over 1.3 R_k; d0 is the distance where the mean blade width (3.6 mm) is `--wmin` pixels (1 px by default: 3.4 m for the camera, 12.4 m for the eye). Survivors are widened by fade_k / F(d) so the projected leaf area is preserved in expectation (Cook et al. 2007's area compensation; in the Boolean model the gap fraction depends only on intensity times mean projected area, so coverage C is preserved too). Blades are drawn as instanced triangle strips (1, 3, 7 or 15 segments by projected length) into a 4x MSAA target, plus a full-screen ground pass that writes the soil's depth. Strip vertices take the mean of the true taper over their half segments (a 1-segment strip is then a trapezoid, not a triangle, so the leaf area stays at the right height), and each strip's width is scaled so its area equals the true ribbon's.
- Sun visibility: a 4096^2 shadow map of the blades within 3 m (on while the camera is below 4 m, fading out from 2.5 m) and, everywhere else and as the fade target, the statistical conditional visibility J / P_v at the fragment's height (below).
- Sky: a face-resolved table V_face(z, n_z): the sky radiance seen through the canopy gaps from height z, integrated over the hemisphere of a face with normal z-component n_z (9 nodes), per density and bend node, computed on the CPU once per sky from K. A steep face sees mostly the low, most-blocked sky; the earlier V_sky(z) x (1 + n_z)/2 shortcut was 11% too bright near the ground. Translucency: the far face's irradiance times the blade's transmittance, for sun and sky.
- Interreflection: x (1 + (rho + tau) p), p the measured recollision probability (the reference truncates at second order too).

**E1, canopy-layer material (beyond the E0 range).** Per pixel, a single-scattering integral over the 8 layers of a turbid canopy whose parameters are all measured from the blades by ray casting (`structure` mode, about a minute on the GPU; no lighting stored, ADR 0010 point 4):
- K(omega) = G * Omega, effective extinction per unit leaf area by direction (12 zenith nodes to 88 deg x 12 azimuths relative to the wind), per density and bend node (5 x 5), from gap fractions through the real blades. Rays start at a height chosen per direction so the expected gap is about exp(-1.5): through the whole canopy near nadir, through the top few centimetres at grazing angles. (Counting gaps through the whole canopy floors K at grazing angles: at 88 deg the true gap is below 1e-20.)
- leaf area profile over 8 layers and the leaf normal distribution per layer (8 x 64 bins) per bend node. The per-layer normals matter: drooping tips at the top are flatter than the bases, and grazing views see only the top; with one height-independent distribution E1 was 10 to 18% too dark.
- recollision probability p per density and bend;
- the sunlit fraction of visible blade surface by layer and sun zenith (6 nodes), ray cast and divided by the model J / P_v: a blade in a tussock is shaded by its own tussock more than a random point at the same height (0.81 to 0.95 in the bottom layer). Applied to E0's statistical sun visibility and to E1's per-layer J.
- the hotspot: the joint sun-and-view gap J at the ground ray-cast at 16 zenith offsets in the principal plane and 16 azimuth offsets across it, fitted with the Kuusk/SAILH correlated-gap form with two correlation lengths and an anisotropy, ln J = ln P_s + ln P_v + sqrt(ln P_s ln P_v) sum_i f_i [a exp(-d h_i / l1) + (1 - a) exp(-d h_i / l2)], d = sqrt(d_par^2 + (d_perp / r)^2) the sun-view ray separation per unit height along and across the sun azimuth. Measured: l1 = 3.1 mm (blade width), l2 = 90 mm (tussock), a = 0.80, r = 0.48: rms relative error 2.4% over both planes; an isotropic single length leaves 8.6%, an isotropic pair 5.6%. Fitting only the principal plane made the correlation too strong 90 degrees from the sun (E0 near rows 8 to 11% bright).
Per pixel the integral is exact per layer in ln J and ln P_v (log-mean of the boundary values, all boundaries in one recursive pass); a midpoint rule is far off at grazing views where one layer is optically thick. The leaf scattering per layer, Gamma_i(sun, view) and G_i(view), comes from a small LUT (5 bends x 8 layers x 16 x 32 view directions) rebuilt every frame for the current sun from the normal histograms and the leaf BSDF. Wind enters E1 through the bend node (tilted normal distributions, profile and K(omega)), from the same gust field as the blades with its octaves cut by the pixel footprint (ADR 0010 point 8); density likewise. E1's sky is reflected from the face turned to the viewer and transmitted from the other face, each with the face-resolved sky table at the layer centre (the mean n_z of the viewer-facing face per layer and view direction is a second channel of the leaf LUT); with both faces lit by their mean sky, E1 was 12% too green and 12% too dark in blue against E0. The sky tables (V_sky(z), V_face(z, n_z), and the per-layer leaf sky irradiance) are integrated on the CPU from K, the normals and the current sky, once per sky (runtime light inputs, not part of a level).

**E0 to E1.** Per pixel, by the footprint f = d / (P sqrt(sin gamma)) (geometric mean of the lateral and along-view footprint at grazing angle gamma, P pixels per radian): E1 weight = smoothstep(0.12 m, 0.25 m, f). The generation pass drops blades where the weight is 1. At a 20 degree view this is about 65 to 136 m (camera); looking along the ground from 1.7 m it is 25 to 45 m.

**Reference.** Brute-force ray casting through every blade at true width, no pruning (`src/trace.wgsl`): a 2D DDA over 0.25 m cells, testing every slot of the 3 x 3 neighbourhood whose root lies within reach of the ray segment; ray-ribbon intersection is exact (the ribbon is a planar quadratic Bezier extruded sideways, so the hit is a quadratic in s). Estimator per sample: sun from the solar disc with a shadow ray, then one cosine ray from each face; a secondary hit adds its own sun (shadow ray) and one sky ray. So paths of order 1 and 2 are exact, order 3 and up are dropped (about (rho+tau) p ~ 2% in green). Rendered at half resolution (each reference pixel covers 2 x 2 engine pixels) with 128 to 256 jittered samples per pixel; engine images are box-downsampled 2 x 2 before comparison.

**Observers.**
- Camera: 1920 x 1080, 60 degree vertical field of view (935 px/rad, 3.3 arcmin per pixel), fixed exposure, ACES fit, sRGB. Errors in 8-bit sRGB luma levels and CIELAB of the display values.
- Eye: same pixel count at 1 arcmin per pixel (18 degree field, 3438 px/rad; foveal 20/20 acuity), no tone curve: CIELAB of linear XYZ with the white of a Lambertian card under the scene's sun and sky. The LOD rules scale with P, so the eye draws blades 3.7 times farther.

**Camera path.** Toward the hero blade (the tallest wide blade rooted within 0.5 m of the origin, followed through the wind below 2 m), from 10 km to 0.1 m on a logarithmic distance schedule, 18 degrees above the horizon at heading 20 degrees, turning towards the blade's face normal below 3 m. Sun a: 45 degrees high at azimuth 110 (side-front morning light). Sun b: 18 degrees high directly behind the approach, so the antisolar point (hotspot) is at the view centre far out.

## Real dimensions used (with sources)

| Quantity | Literature | Ours |
|---|---|---|
| Species (Wasatch subalpine meadow) | NRCS ecological sites R047XA614UT "Subalpine Loam" (mountain brome and Columbia needlegrass dominant, slender wheatgrass the rhizomatous dominant) and R047XA611UT "Subalpine Clay Loam" (tall forbs and mountain brome, 7,200 to 10,600 ft), edit.sc.egov.usda.gov/catalogs/esd/047X | mountain brome 30%, slender wheatgrass 25%, Idaho fescue 15%, needlegrass 15%, sedge 15% of blades (Idaho fescue and sedges as Wasatch meadow members UNVERIFIED) |
| Mountain brome (*Bromus carinatus* var. *marginatus*) | blades 8 to 25 cm long, 1 to 12 mm wide; culms 45 to 120 cm (Flora of North America vol. 24, Barkworth et al. 2007, via SEINet) | 6 mm x 18 cm mean, x(0.75..1.25) width, x(0.6..1.4) length |
| Slender wheatgrass (*Elymus trachycaulus*) | blades 2 to 5 (8) mm wide (FNA vol. 24); length not found | 3.5 mm x 15 cm (length UNVERIFIED) |
| Idaho fescue (*Festuca idahoensis*) | blades (5) 8 to 25 (35) cm, flat 1 to 3 mm (DELTA *Festuca of North America*) | 1.5 mm x 16 cm |
| Letterman / Columbia needlegrass (*Achnatherum*) | blades 0.5 to 2 mm wide, culms 15 to 90 cm (FNA, A. lettermanii) | 2 mm x 18 cm |
| Sedge (*Carex*) | not measured here | 4 mm x 22 cm (UNVERIFIED) |
| Leaf area index | alpine meadows 0.8 to 2.4 at peak biomass (Annals of Botany 2008, snowmelt gradient; authors UNVERIFIED) | 1.5 at the default density 0.68, 2.2 at density 1 (measured by `structure`) |
| Leaf inclination | global grassland mean 47 degrees from horizontal, spherical distribution 57.3 (ESSD 17:1347, 2025; authors UNVERIFIED) | base lean 0.56 to 0.87 rad from vertical per species, x(0.6..1.4), tip 1.7x |
| Tiller density | about 1,000 tillers per m^2 in experimental bunchgrass plots (Briske and Anderson 1990, Oikos, little bluestem; proxy only) | 3,200 blades per m^2 at density 0.68, 4,691 at density 1 (blades, not tillers; a tiller carries several) |
| Leaf optics | green leaf reflectance about 0.05 / 0.10-0.13 / 0.05 and transmittance 0.01-0.02 / 0.08-0.12 / 0.02-0.04 at 450 / 550 / 650 nm (typical PROSPECT values, UNVERIFIED) | S8 hero optics (above) |
| Hotspot width | half-widths mostly 1 to 2 degrees, 1 to 5 over forest and desert (Breon, Maignan, Leroy, Grant 2002, JGR, POLDER) | correlation lengths 3.0 mm and 90 mm; the ray-cast joint gap at the ground (sun 40 deg) loses half its excess over independent gaps 1.3 deg from the antisolar point (principal plane) |

## Limits

- **Over budget in the blade bands:** 3.3 to 8.1 ms p99 at 1080p against a proposed 2.0 ms grass slice (E1 alone 0.76 ms). The cost is rasterizing up to 2.6 M sub-pixel strips into 4x MSAA. Paths, in order: a compute rasterizer that splats sub-pixel blades as coverage (S1b measured it winning for sub-pixel triangles); a larger `--wmin` (fewer, wider blades; see Results); handing over to E1 earlier once E1 carries pixel texture. Timed: camera and eye under sun a.
- **The E0/E1 handoff fails the 0.5-level gate by about 8x** (CPU driver). The mean levels are each within about 3% of the reference, but on opposite sides: E0 is 2 to 5% bright, E1 2 to 4% dark. The sun term carries the split; the sky term agrees within 3.5% after s13-023. Candidates not yet tested: the 8 x 8 normal bins (45 deg in azimuth) behind E1's leaf scattering; correlation between a face's orientation and whether it is sunlit, which neither E0 nor E1 models; E0's widened blades at the edge of their range.
- **E1 has no per-pixel texture.** The ADR 0010 contract preserves means (R, C, T, J), not variance; the reference and E0 have strong pixel-scale texture where a pixel holds a few blades. The edge where E0 ends shows as a texture change. Path: a hash-driven per-pixel variance term in E1 scaled by the expected blade count per footprint.
- **Popping in the blade bands** (12 to 17% of pixels over 2 levels per frame at 480 x 270, S7 gate 1e-4): continuous widening of sub-pixel blades flips MSAA samples. Paths: widen in discrete hash-dithered steps only when a pruning level changes; or draw blades thinner than a pixel as coverage into a resolve buffer (S1b's compute rasterizer).
- Structure tables are measured at a fixed sun for the hotspot (40 deg), at density 0.68 and bend 0.3 for the hotspot and the sunlit correction, and from 32 samples per blade. Varying density or bend changes them by an unmeasured amount.
- Single scattering through the canopy is exact per layer, multiple scattering is one recollision factor; the reference stops at second order (about 2% missing in green).
- Accuracy at 1080p, the eye observer's timing, shimmer and wind coherence vs reference were not run on the GPU (the shared queue was too long; rerun with `./run-all.sh stills ladder pop shimmer wind`, plus `bench.sh sunb "--sun b"` under the exclusive lock). Wind coherence across levels holds by construction (one gust field; E1 reads it through the bend node, cut to the pixel footprint) but was not measured against the reference here.
- Species mix and some dimensions are UNVERIFIED (table above); optics are S8's hero blade tinted per species.

## Verdict

Not yet. A meadow can be drawn from 10 km to 0.1 m with every level prefiltered from the blades and no hand tuning, and the mean brightness of each level stays within about 3.6% of brute-force ray casting through every blade, but it is not within budget and the handoffs are far from invisible: the blade bands cost 3.3 to 8.1 ms p99 at 1080p against a 2.0 ms slice, the E0 to E1 step is 1 to 7 levels against a 0.5-level gate, E1 lacks pixel texture, and thinned blades pop. Each of these has a measured cause or a short list of candidates (Limits). The measured-structure approach itself worked: every fix in this spike (adaptive K at grazing angles, per-layer normals, log-mean integration, face-resolved sky, anisotropic two-scale hotspot, sunlit correction) came from comparing a level with the reference and measuring the missing quantity from the blades, never from a tuned constant.

## Rerun

```sh
export CARGO_TARGET_DIR=/data/stw/cargo-target/s13
cargo build --release
./run-all.sh            # every GPU measurement, each step its own short gpu-lock hold (shared for
                        # correctness, exclusive for bench.sh); steps: structure stills ladder bench pop shimmer wind
./ladder.sh a,b cam,eye 10000,2000,300,50,5,0.5,0.1   # the ladder alone: resumable, at most 200 s of reference per lock hold
python3 analyze.py ladder bench base eye sunb pop cam eye shimmer wind
```

Single modes: `s13-meadow structure | still <dist> [--ref] [--eye] [--sun b] | ladder | sunlit | bench | pop | shimmer | wind`. Diagnostics: `--nosun`, `--nosky`, `--noms` (single scattering, engine and reference), `--nohot`, `--only1` (E1 everywhere).

**Without the GPU** (no lock needed): `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json S13_CAPDIV=8 S13_OUT=/data/stw/out/s13-lvp` runs everything on lavapipe. `S13_CAPDIV` divides the blade buffers (lavapipe binds at most 128 MiB); `S13_OUT` keeps its outputs apart (analyze.py reads the same variable). Use `--res 480x270 --spp 4`: a 50 m reference then takes about 8 minutes.

Outputs go to `../../out/s13/` (a symlink to `/data/stw/out/s13` here: raw images are 25 MB each).
