# Spike S13: a mountain meadow from 10 km to one blade

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s13-meadow-all-scales.md](../../tasks/spikes/s13-meadow-all-scales.md).

**Question:** can billions of grass blades in a Wasatch meadow be drawn from 10 km down to one blade (where S8's hero blade takes over), within budget, with no visible handoffs, correct shadows, translucency and wind, through both a camera and an eye observer?

RESULTS_PLACEHOLDER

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
- the hotspot: the joint sun-and-view gap J at the ground ray-cast at 16 zenith offsets in the principal plane and 16 azimuth offsets across it, fitted with the Kuusk/SAILH correlated-gap form with two correlation lengths and an anisotropy, ln J = ln P_s + ln P_v + sqrt(ln P_s ln P_v) sum_i f_i [a exp(-d h_i / l1) + (1 - a) exp(-d h_i / l2)], d = sqrt(d_par^2 + (d_perp / r)^2) the sun-view ray separation per unit height along and across the sun azimuth. Measured: l1 = 3.1 mm (blade width), l2 = 90 mm (tussock), a = 0.80, r = 0.48: rms relative error 2.4% over both planes; an isotropic single length leaves 8.6%, an isotropic pair 5.6%. Fitting only the principal plane made the correlation too strong 90 degrees from the sun (E0 near rows 8 to 11% bright).
Per pixel the integral is exact per layer in ln J and ln P_v (log-mean of the boundary values, all boundaries in one recursive pass); a midpoint rule is far off at grazing views where one layer is optically thick. The leaf scattering per layer, Gamma_i(sun, view) and G_i(view), comes from a small LUT (5 bends x 8 layers x 16 x 32 view directions) rebuilt every frame for the current sun from the normal histograms and the leaf BSDF. Wind enters E1 through the bend node (tilted normal distributions, profile and K(omega)), from the same gust field as the blades with its octaves cut by the pixel footprint (ADR 0010 point 8); density likewise. The sky tables (V_sky(z), V_face(z, n_z), and the per-layer leaf sky irradiance) are integrated on the CPU from K, the normals and the current sky, once per sky (runtime light inputs, not part of a level).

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
| Leaf area index | alpine meadows 0.8 to 2.4 at peak biomass (Annals of Botany 2008, snowmelt gradient; authors UNVERIFIED) | LAI_MEASURED |
| Leaf inclination | global grassland mean 47 degrees from horizontal, spherical distribution 57.3 (ESSD 17:1347, 2025; authors UNVERIFIED) | base lean 0.56 to 0.87 rad from vertical per species, x(0.6..1.4), tip 1.7x |
| Tiller density | about 1,000 tillers per m^2 in experimental bunchgrass plots (Briske and Anderson 1990, Oikos, little bluestem; proxy only) | BLADES_MEASURED |
| Leaf optics | green leaf reflectance about 0.05 / 0.10-0.13 / 0.05 and transmittance 0.01-0.02 / 0.08-0.12 / 0.02-0.04 at 450 / 550 / 650 nm (typical PROSPECT values, UNVERIFIED) | S8 hero optics (above) |
| Hotspot width | half-widths mostly 1 to 2 degrees, 1 to 5 over forest and desert (Breon, Maignan, Leroy, Grant 2002, JGR, POLDER) | HOT_MEASURED |

## Rerun

```sh
export CARGO_TARGET_DIR=/data/stw/cargo-target/s13
cargo build --release
B=$CARGO_TARGET_DIR/release/s13-meadow
G="/home/roman/simulate_the_world/tools/gpu-lock --shared"
$G $B structure                 # structure tables from the blades (about STRUCT_TIME)
$G $B still 50 --sun a          # one engine frame; add --ref for a reference, --eye for the eye observer
$G $B ladder                    # engine, E0-only, E1-only and reference at 10 km .. 0.1 m, suns a and b, both observers
/home/roman/simulate_the_world/tools/gpu-lock ./bench.sh base "" eye "--eye" sunb "--sun b"   # timings (exclusive lock)
$G $B pop; $G $B pop --eye --tag eye
$G $B shimmer
$G $B wind
python3 analyze.py ladder bench base eye sunb pop cam eye shimmer wind
```

Outputs go to `../../out/s13/` (a symlink to `/data/stw/out/s13` here: raw images are 25 MB each).
