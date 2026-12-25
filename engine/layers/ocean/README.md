# Layer: Ocean (`ocean`)

**Maturity:** M1 (Specced)
**Bands:** B0-B3 (orbit to coast). M2 delivers B0-B1 only; B2-B3 explicit waves are deferred (Decision 1)
**Depends on:** `planet-shape` (EGM2008 geoid: sea surface height), `terrain` (seafloor from GEBCO, coastline as terrain/sea-level intersection, cluster machinery for the water surface), `atmosphere` (sun radiance, sky radiance, transmittance, aerial perspective), `clouds` (cloudy sky view, cloud shadow), `celestial` (sun direction), `render-core` (frame graph, visibility buffer, `color.hdr`), `core-coords` (`SimTime`, anchors), `procgen-core` (seeds), `data-pipeline` (ocean state snapshot, chlorophyll pages, ocean coverage pages), `wind` (later; ERA5 10 m wind until then)
**Depended on by:** `water-lakes` (shared `water_surface` module and the `water.surface` pass, Decision 2), `lighting-gi` (water as a reflector, ice albedo), `wind` (sea surface roughness length, later), `camera-optics` (glint luminance for exposure), `bench`

## Purpose

The global ocean and its sea ice as seen from orbit and on the way down: where the sea is, its colour (light scattered back out of the water column), the reflected sky, the sun glint, whitecaps, and sea ice. This layer also owns the **shared water-surface optics and wave machinery** (`water_surface` Slang module and the `water.surface` pass) that `water-lakes` uses for inland water. It is **not** responsible for the seafloor height (`terrain`, from GEBCO), lakes, ponds and marsh (`water-lakes`), rivers (`water-rivers`), clear-air scattering above the water (`atmosphere`), clouds and their shadows (`clouds`), wind fields (`wind`), fish and plankton as objects (`fauna-aquatic`), or underwater views (no layer yet; not on The Dive).

## Decision 1: what the ocean has to be for The Dive (and whether it belongs in Phase 2)

The brief asked whether the ocean belongs in Phase 2 at all, given that The Dive lands in a desert valley. Measured against the path:

- **The orbital start is mostly ocean.** Earth is 70.8% ocean (361.1 of 510.1 million km^2), and the opening shot looks over the Pacific ("cloud systems over the Pacific"), so in the first seconds of The Dive the ocean and clouds are most of the lit disc. The ocean is the backdrop every cloud is judged against, and the sun glint is the brightest non-cloud feature on the disc (see numbers below). A wrong ocean is visible for the whole B0 segment.
- **The camera never gets close to an ocean.** The Pacific coast is about 900 km west of Salt Lake City. From 200 km altitude the horizon is 1,596 km away, so the coast is visible only low on the horizon through heavy aerial perspective, at roughly 1 km per pixel. Below 10 km altitude the horizon is 357 km away: no ocean at all. Wave geometry is never resolved anywhere on The Dive (a 200 m swell needs a camera within about 23 km to span 8 pixels).

**Verdict:** the ocean belongs in Phase 2 **only as its statistical B0-B1 representation**: geoid surface, coverage mask, Cox-Munk glint, sky reflection, water colour from measured chlorophyll, whitecap fraction, sea ice. That is per-pixel analytic shading, about one sitting per piece, and it covers the largest area of any layer at the Dive's start. **Explicit cascaded FFT waves, shoaling, surf and swash (B2-B3) are deferred** to after the Dive reaches M2: they cost real engineering and nothing on the golden paths would show them. The wave-spectrum machinery is still specced here because `water-lakes` needs it first (Great Salt Lake waves at B2-B3 on `valley-flyover`, ponds at B4), and the ocean's coast later reuses it with swell and depth terms. Task `ocean-0008` is created with status `deferred`.

## Decision 2: one water-surface renderer for ocean and lakes, owned here

A pixel is water or not; the optics are the same for sea, brine and ponds (Fresnel reflection, slope statistics, light scattered up out of the water column, bottom reflection, foam, ice). Only parameters differ: refractive index, inherent optical properties (IOPs), wind fetch, depth, level. Two layers each running a full-screen pass would double the cost at B0, where both appear. So:

- `ocean` owns the `water_surface` module (BRDF, slope-variance filtering, IOP upwelling model, wave spectrum and FFT cascades, foam) and one pass, `water.surface`, that shades **every** water pixel.
- Water bodies are rows in one body table: body 0 is the world ocean (published here); lakes, ponds and marsh are rows published by `water-lakes`. Per-pixel parameters come from the body row plus spatial fields (wind, chlorophyll, ice, salinity).
- When `materials` is specced, the BRDF part may move there (LAYERS.md lists water under `materials`). The interface below is written so that move changes an import, not the shading.

## Decision 3: ocean state from the same real day as the clouds; colour from a climatology

`clouds` renders one deterministic ERA5 weather day (clouds Decision 1). The ocean reads its **wind, sea ice and wave fields from the same ERA5 snapshot**: 10 m wind (`u10`, `v10`), sea-ice concentration (`siconc`), significant wave height, mean period and direction of wind sea and swell (ERA5 wave model, 0.5 deg). This keeps glint, whitecaps and cloud systems physically coherent (a cyclone's cloud spiral sits over its own high winds and whitecaps) and costs nothing extra in licensing (ERA5 is CC BY 4.0, already in the `open` profile through `clouds`).

**Chlorophyll is the exception: a monthly climatology, not the day.** Daily ocean-colour retrievals are mostly missing under the clouds we are drawing (global cloud fraction about 67%, King et al. 2013), so a single day has holes exactly where they cannot be seen anyway, and filling them needs a model. The chlorophyll field varies slowly compared with cloud (weeks, not hours), so a month-of-year climatology over 1998 to 2020 (ESA OC-CCI, CC BY 4.0, to be confirmed in the catalog; or NASA OBPG MODIS-Aqua, NASA open data policy) is a fair sample of the Natural Present's colour. Known loss: individual blooms, eddies and filaments are smoothed. Satellite reflectance (Rrs) is **never** an input (it is the realism target; pasting it would be "satellite imagery as texture", which principle 3 forbids). Chlorophyll is a physical property of the water, like soil maps, and the forward optical model has to turn it into colour under any sun, view, wind and depth.

Natural Present caveats, stated: present-day coastal eutrophication (Baltic, northern Gulf of Mexico, East China Sea) raises chlorophyll above a human-free baseline; 1991 to 2020 Arctic sea ice is already reduced by warming, which ADR 0004 accepts by adopting 1991 to 2020 normals. Both are kept at M2 and listed in Open questions.

## Decision 4: geometry and BRDF share one slope budget (orbit to shore consistency)

The consistency contract for water is about **slope variance**. Sun glint and sky reflection depend almost only on the distribution of surface slopes. Following Bruneton, Neyret and Holzschuch (2010):

```
sigma2_total(W, dir)  = Cox-Munk mean square slope for the local wind (upwind, crosswind)
sigma2_geom(footprint)= slope variance of the waves explicitly resolved at this pixel's footprint
                        (integral of k^2 S(k) over the spectrum bands the FFT cascades resolve, minus those filtered out)
sigma2_brdf           = sigma2_total - sigma2_geom      (must stay >= 0; asserted in tests)
```

At B0-B1 nothing is resolved, so the BRDF carries all of Cox-Munk. When explicit waves appear (lakes at B2, ocean coast later), they take their share and the BRDF narrows by exactly that much, so the mean reflected radiance of a block does not change between bands. This only works if the wave spectrum's own mean square slope does not exceed Cox-Munk at that wind: the short-wave end therefore uses the Elfouhaily et al. (1997) unified spectrum, whose curvature spectrum was fitted to Cox-Munk's slope statistics, on top of a JONSWAP peak (fetch-limited for lakes, ERA5 wave parameters for the ocean). Tested by `water.mss_vs_coxmunk` and `ocean.lod_radiance_delta`.

**Amended by measurement (ocean-0002, 2026-12-10; accepted by the lead).** The assumption above is false: integrated over all wavenumbers, the Elfouhaily spectrum's mean square slope exceeds Cox-Munk's for fully developed seas at every wind: by 8 to 16% in total at 5 to 15 m/s (13% upwind and 5% crosswind at 7 m/s), 26% at 3 m/s and 55% at 2 m/s, where the spectral peak alone carries more slope than Cox-Munk measured. Above 5 m/s that is about Cox-Munk's +-0.004 error bar, so it does not contradict Elfouhaily's fit, but it is enough to make `sigma2_total - sigma2_resolved` negative once explicit waves resolve most of the spectrum. So the resolved share is now defined as a **fraction of Cox-Munk**: `sigma2_resolved = sigma2_total x (spectrum slope variance below k_cut) / (spectrum slope variance, all k)`, per component (`stw_ocean::spectrum::slope_variance_resolved`). The spectrum decides only how much of the slope variance a footprint resolves; Cox-Munk fixes the total, `sigma2_brdf >= 0` holds by construction (unit test over W 0.5 to 25 m/s, inverse wave age 0.84 to 5, k_cut 10^-3 to 10^4 rad/m), and the explicit-wave generator (ocean-0008, water-lakes) must scale its amplitudes by the same per-component factor so geometry and BRDF still add up to Cox-Munk. Also measured: Elfouhaily's eq. 44 short-wave amplitude alpha_m turns negative below about 2.5 m/s wind (u* < c_m / e); clamped to 0.

## What reality looks like

| Quantity | Value | Source |
|---|---|---|
| Ocean area | 361.1 million km^2, 70.8% of Earth's surface; mean depth 3,688 m | Charette and Smith 2010, Oceanography 23(2); area arithmetic |
| Refractive index, Fresnel reflectance at normal incidence | seawater (35 g/kg) about 1.3395: R0 = 0.0211; fresh water 1.333: R0 = 0.0204. Reflectance stays near 2% to about 50 deg incidence and reaches 100% at grazing, so the sea is dark from above and mirror-like at the limb | Fresnel equations; index from standard tables (Quan and Fry 1995 model); arithmetic |
| Pure water absorption | 0.00635 /m at 440 nm, 0.0565 at 550, 0.465 at 680: e-folding depth about 157 m in blue, 18 m in green, 2 m in red. This is why open ocean is blue and why red light never comes back out | Pope and Fry 1997, Appl. Opt. 36 |
| Water-column colour | open-ocean chlorophyll ranges about 0.02 mg/m^3 (subtropical gyres) to over 10 mg/m^3 (upwelling, coastal blooms); clear-water remote-sensing reflectance Rrs(443) about 0.01 /sr, falling as chlorophyll rises, while Rrs(555) rises: blue gyres, green productive water | Morel and Maritorena 2001, JGR 106; NOMAD in situ set (Werdell and Bailey 2005); ranges approximate |
| Diffuse ocean albedo | about 0.06 to 0.07 for diffuse light; direct-beam albedo rises from about 0.03 at high sun to over 0.3 at 80 deg solar zenith | Payne 1972, J. Atmos. Sci. 29; Jin et al. 2004, GRL 31 |
| Wave slope statistics (clean surface, wind W at 12.5 m) | upwind variance 3.16e-3 W, crosswind 0.003 + 1.92e-3 W, total 0.003 + 5.12e-3 W (+-0.004). W = 2, 7, 10, 15 m/s gives total 0.013, 0.039, 0.054, 0.080: rms facet tilt 6.6, 11.1, 13.1, 15.8 deg. Slicks reduce it to 0.008 + 1.56e-3 W. Gram-Charlier skewness and peakedness terms make the glint asymmetric up and downwind | Cox and Munk 1954, JOSA 44(11); confirmed from space by Breon and Henriot 2006, JGR 111 (POLDER); arithmetic |
| Sun glint brightness | glint reflectance factor rho_g = pi rho(omega) p(z_x, z_y) / (4 cos theta_s cos theta_v cos^4 beta). At the specular point with sun and view at 30 deg: 0.19 at W = 7 m/s and 0.56 at W = 2 m/s (0.1935 and 0.5605 with the Fresnel factor at the facet's 30 deg incidence, F = 0.0221; the first version of this row used R0 = 0.0211 and was 4.7% low; ocean-0002), against about 0.02 to 0.05 for the water body itself and 0.5 to 0.8 for thick cloud. Calm seas glint as bright as clouds | Cox and Munk 1954 formula; arithmetic with the row above |
| Glint size from orbit | from 700 km altitude with the sun at 30 deg zenith, the region brighter than e^-2 of the glint peak is about 300 km across at W = 3 m/s and over 500 km at W = 12 m/s (wider winds, dimmer and broader glint) | numerical integration of the Cox-Munk distribution (isotropic approximation), this spec |
| Whitecaps | fraction W_c = 3.84e-6 U10^3.41: 0.09% at 5 m/s, 0.29% at 7, 1.0% at 10, 3.9% at 15, 10.5% at 20. Effective whitecap reflectance about 22% in the visible (fresh foam brighter, ageing foam darker) | Monahan and O'Muircheartaigh 1980, JPO 10; Koepke 1984, Appl. Opt. 23 |
| Global ocean wind | mean 10 m wind about 7 m/s, with storm tracks above 10 m/s and the subtropical highs and doldrums below 5 | scatterometer climatologies (e.g. Risien and Chelton 2008); value UNVERIFIED, ERA5 snapshot supplies the real field |
| Sea ice extent, 1991 to 2020 medians of monthly means | Arctic: March 15.13, June 11.34, September 5.67 million km^2. Antarctic: February 2.98, June 13.34, September 18.62 million km^2. On The Dive's date (21 June) the Arctic pack is near its June value and the Antarctic is growing | NSIDC Sea Ice Index G02135 v4 monthly files, medians computed in this spec over 1991 to 2020 |
| Sea ice albedo | snow-covered ice about 0.8 to 0.87, bare ice about 0.5 to 0.65, melt-ponded ice about 0.2 to 0.4, open water about 0.07; June Arctic ice is in early melt | Perovich et al. 2002, JGR 107(C10); approximate |
| Wind waves (fully developed, for scale) | a 10 m/s wind over unlimited fetch: significant height about 2.4 m, peak period about 8 s, peak wavelength about 95 m (Hs = 0.21 U^2 / g and omega_p = 0.877 g / U with U at 19.5 m, about 1.07 U10); swell from distant storms has periods of 10 to 20 s and wavelengths of 150 to 600 m | Pierson and Moskowitz 1964, JGR 69; deep-water dispersion lambda = g T^2 / (2 pi) |
| Pixel footprint (1080p, 935 px/rad) | 10,000 km: 10.7 km; 400 km: 428 m; 100 km: 107 m; 10 km: 10.7 m; 1 km: 1.07 m | arithmetic (as ADR 0006) |
| When waves become visible | a wavelength spans 8 px (geometry) within lambda / 8 x 935 of the camera and 2 px (normal detail) within lambda / 2 x 935: 200 m swell 23 km and 94 km; 36 m wind sea 4.2 km and 17 km | arithmetic |

## Representation per scale band

| Band | What the ocean is here | Representation | Source | Handoff to next band |
|---|---|---|---|---|
| B0 (10,000 to 200 km) | Blue disc, sun glint smear hundreds of km wide, white sea ice, limb reflection | Water surface on the geoid, shaded per pixel: Fresnel x sky radiance (sky view sampled in the reflected direction, blurred by sigma2_total), Cox-Munk glint (anisotropic, oriented by the snapshot wind), upwelling radiance from the IOP model (chlorophyll page) with a shallow-water bottom term where GEBCO depth is under about 30 m, whitecap fraction (Monahan) x foam reflectance, sea-ice concentration blend. Coast: ocean coverage fraction per cell (antialiased, from the pipeline) | ERA5 snapshot (wind, ice), chlorophyll climatology, GEBCO via `terrain`, coverage pages | none: same shading at every band; sub-grid wind and chlorophyll variation fade in as zero-mean modulation by footprint |
| B1 (200 to 10 km) | Coasts, shelf colour, ice floes, wind-roughness patches; on The Dive only as a distant horizon | Same, plus: wind gustiness modulates sigma2 with a zero-mean field (mean reflectance preserved); ice floes as a procedural pattern whose area fraction equals `siconc`; coastline from the per-pixel intersection of the sea surface with `terrain` once terrain nodes reach data resolution | same, plus `procgen-core` noise | **B1 to B2 (deferred):** explicit wave normals fade in by footprint (Decision 4), BRDF narrows by sigma2_geom |
| B2 (10 to 1 km), deferred | Swell lines and wind sea visible as texture; whitecaps as patches | Cascaded FFT wave field (3 cascades, below) used for normals only; foam from the surface Jacobian with coverage held to Monahan (Dupuy and Bruneton 2012) | ERA5 wave parameters (swell and wind sea), JONSWAP + Elfouhaily spectrum, Hasselmann directional spreading | **B2 to B3:** geometry displacement fades in within about 2 km |
| B3 (1 km to 100 m), deferred | Breaking waves at the shore, shoaling, refraction, swash | Displaced FFT geometry; TMA depth-limited spectrum (Bouws et al. 1985) from GEBCO depth; shoreline interaction (later: water surface wavelets, Jeschke et al. 2018) | as B2, plus depth | terminal for this layer (beach close-ups below 100 m are not in scope; a future `water-flow` or `micro-water` task) |

**Wave field (shared with `water-lakes`).** Tessendorf (2001) FFT synthesis on a regular grid: amplitudes from the directional spectrum S(k) D(theta) (Horvath 2015 recipe: JONSWAP or TMA, Hasselmann et al. 1980 spreading, swell as a narrow second component), Elfouhaily short waves for the capillary-gravity range. Three cascades of 256^2 with tile lengths in irrational-looking ratios (for example 1,024 m, 117 m, 13.7 m for the ocean; lakes choose their own from fetch) so tiling does not show; each cascade keeps only its wavenumber band. Choppy displacement (lambda about 1) and the Jacobian for foam.

**Determinism and time.** The wave field is ephemeral output (ADR 0008): recomputed every frame as a pure function of (position, `SimTime`, snapshot, seed). Spectrum amplitudes and phases come from `procgen-core` hashes of the integer wavevector index (k_x, k_y, cascade, body id), never from floats. Dispersion is quantized to multiples of omega0 = 2 pi / 2,048 s (Tessendorf's looping trick), so every mode's phase is n_k omega0 (t mod 2,048 s), with `t mod 2,048 s` reduced exactly on the CPU from integer `SimTime` ticks (the same 2,048 s rebase period `core-coords` uses). f32 phase is then exact to one rounding at any date. CPU and GPU agree within the continuous tolerance of AGENTS.md rule 3.

## Inputs

- `planet-shape`: geoid undulation N (GPU 5' bicubic grid, 0.059 m worst over ocean; CPU 2.5'); geodetic conversion; local up. Sea surface ellipsoidal height = N (no mean dynamic topography or tides at M2).
- `terrain`: seafloor height (GEBCO 2026 through the pipeline, public domain); `terrain_height` for depth; the selection and cluster machinery, used with a second height provider for the water surface (contract request, Open questions).
- `atmosphere`: `sun_radiance(pos_rel_camera)`, `sky_radiance(view_dir)`, `atmosphere.sky_view_lut`, `transmittance_to_top`, `apply_aerial_perspective` (radiance units and Rec.709 convention unchanged).
- `clouds`: `clouds.sky_view` (cloudy sky in reflections), `cloud_sun_transmittance(pos_rel_camera)` (cloud shadows on the sea and on the glint).
- `celestial`: sun direction.
- `render-core`: visibility buffer with a water material id, `vis.depth`, a depth copy before the water cluster group (`vis.depth_solid`, contract request), `color.hdr`, `frame.uniforms` (`pre_exposure`, frame index).
- `core-coords`: `SimTime` (integer ticks; exact `t mod 2048 s`), anchors.
- `procgen-core`: `seed4` for wave amplitudes, phases, floe patterns.
- `data-pipeline`: (1) ocean state snapshot `stw.ocean.snapshot/1` (below) for the clouds' default day; (2) chlorophyll pages (month of year, log10 mg/m^3 as u8, about 4 km); (3) ocean coverage pages (u8 fraction of each cell that is connected ocean below sea level, built by flood fill from open-ocean seeds over un-humaned terrain, so polders without dikes flood and inland basins below sea level, such as the Dead Sea and the Caspian, do not).
- `wind` (later): 10 m wind vector at a point and time with gusts; until `wind` is specced, the snapshot's `u10, v10`.

Ocean state snapshot (`stw.ocean.snapshot/1`, written by the pipeline from the same ERA5 date and hour as `stw.clouds.snapshot/1`): 0.25 deg grid, per cell `u10, v10` (f16), `siconc` (u8), and from the 0.5 deg wave model, regridded: `swh_windsea, mwp_windsea, mwd_windsea, swh_swell, mwp_swell, mwd_swell` (f16). About 14 B per cell, 15 MB per snapshot. Header: snapshot id (shared with clouds), source, valid time, attribution "Generated using Copernicus Climate Change Service information".

## Outputs (contract)

CPU (`stw-ocean`):

```rust
pub struct OceanParams {                 // versioned; a change is a world change (determinism hash)
    pub version: u32,
    pub snapshot: SnapshotId,            // same id as CloudParams.snapshot
    pub chl_month: u8,                   // 1..=12, from the bench/world date
    pub foam_reflectance: f32,           // 0.22 (Koepke 1984)
    pub cascades_m: [f32; 3],            // FFT tile lengths (used from B2, deferred for ocean)
}
pub struct OceanState { pub wind10: [f32; 2], pub siconc: f32, pub chl_mg_m3: f32,
                        pub windsea: WaveParams, pub swell: WaveParams }
pub fn ocean_state(pos: WorldPos, p: &OceanParams) -> OceanState;        // bilinear on the snapshot and pages
pub fn sea_surface_height(pos: WorldPos) -> f64;                          // ellipsoidal metres = geoid N (M2)
pub fn ocean_coverage(key: CellKey) -> f32;                               // 0..1, from coverage pages
```

Shared shader module `water_surface` (Slang), used by `water-lakes`:

```text
struct WaterBody { kind: u32 /*0 ocean, 1 saline lake, 2 fresh lake, 3 pond, 4 marsh*/, n_water: f32,
                   iop_set: u32, level_mode: u32, ice_mode: u32 }
fn slope_variance_total(wind10: vec2f, surfactant: f32) -> vec3f        // Cox-Munk (s_up, s_cross, wind azimuth); each >= 1e-3
fn slope_variance_resolved(footprint_m: f32, spectrum: SpectrumParams) -> vec2f  // fraction of Cox-Munk (Decision 4 amendment)
fn sigma2_brdf(total: vec3f, resolved: vec2f) -> vec3f
fn water_brdf_glint(n_water, sigma2: vec3f, l, v) -> f32                 // Cox-Munk distribution, Fresnel, height-correlated Smith
fn water_brdf_ms(d_l, d_v, moment) -> f32                                // energy compensation lobe (table fetch wired in ocean-0005)
fn water_sky_reflection(sigma2, v, n) -> vec3f                           // reads atmosphere / clouds sky views
fn upwelling_unpack(texel: uint4) -> UpwellingSample                     // band Rrs (signed) and band k from the LUT, one fetch
fn water_upwelling_rrs(s: UpwellingSample, depth_m, bottom_albedo: vec3f, cos_sun_w, cos_view_w) -> vec3f  // Lee et al. 1999 shallow-water form
fn water_wave_sample(pos_rel_camera, footprint_m) -> (displacement: vec3f, normal: vec3f, jacobian: f32)
```

GPU resources:

| Resource | Format | Meaning | Written by |
|---|---|---|---|
| `water.body_table` | storage buffer of `WaterBody` | body 0 = world ocean (this layer); other rows from `water-lakes` | `ocean.upload`, `water-lakes.upload` |
| `ocean.state_tex` | 1440 x 721 `Rgba16Float` x 2 | wind, ice, wave parameters of the snapshot | `ocean.upload` (on snapshot change) |
| `ocean.chl_tex` | 4320 x 2160 BC4 (9 km), finer pages streamed near coasts | log chlorophyll for the month | `ocean.upload` |
| `water.cascades` | 3 x 256^2 `Rgba16Float` (displacement, slopes, Jacobian) | wave field; generated only while explicit waves are visible | `water.waves` |
| `water.surface_radiance` | written into `color.hdr` | shaded water, x `pre_exposure`, before `atmosphere.composite` | `water.surface` |

Passes: `water.waves` (FFT cascades, generation phase, skipped when no water pixel is within explicit-wave range), `water.surface` (material resolve for every water pixel, after the visibility buffer and `clouds.shadow`, before `atmosphere.composite`, so aerial perspective and clouds composite over water unchanged).

Tolerances others may rely on: CPU vs GPU glint BRDF within 1e-3 relative; `sigma2_brdf >= 0` everywhere; ocean coverage aggregated from children equals the parent within one u8 step; discrete decisions (floe ids) bit-identical.

## Budgets

ARCHITECTURE.md section 6 has no water line. Water shading **is** material resolve for water pixels, and water pixels are pixels no land material shades (in shallow water the bed is still resolved, at reduced cost because it is attenuated). Proposal, needs the lead's decision on `bench/budgets.toml`:

- **`pass.water` (ocean and lakes together) p99 <= 0.4 ms at every band, as a sub-line of the 1.5 ms Material resolve line** (`material.resolve + water.surface <= 1.5 ms` per frame). No change to the frame plan's total. The worst point for water is B0 over the Pacific (water on most of the disc, per-pixel glint, sky and upwelling, no explicit waves); the worst point for land materials is B3-B4 vegetation, where water is a few percent of the screen. The bench checks the combined line on every golden path.
- **Bottom-up estimate for B0:** about 1.5 M water pixels x (one sky-view fetch, one chlorophyll fetch, one state fetch, one IOP LUT fetch, about 200 ALU ops): about 6 M fetches and 0.3 GFLOP, far under the GPU's rates; the cost is the full-screen read and write of `color.hdr` and the visibility buffer (about 25 MB per frame), about 0.05 to 0.1 ms. Estimated 0.15 to 0.25 ms. Measured in `ocean-0005`.
- **Explicit waves (lakes from M2, ocean coast deferred):** `water.waves` 3 x 256^2 FFTs about 0.05 to 0.1 ms (estimate; counted inside the 0.4 ms), only when explicit-wave water is within range.
- **VRAM:** budget 64 MB (ocean): state textures 16 MB, chlorophyll 5 MB at 9 km (BC4) plus 16 MB of coastal pages, cascades 3 MB, LUTs under 1 MB, margin.
- **Disk:** budget 1.5 GB: chlorophyll climatology 12 months at 4 km (about 0.3 GB zstd), ocean snapshots for the default day hourly (24 x 15 MB raw, about 0.15 GB), ocean coverage pages (inside `terrain`'s pyramid budget if stored as a terrain-aligned layer, otherwise about 0.5 GB). GEBCO itself is in `terrain`'s 60 GB.

## Metrics

Reference stack: the Cox-Munk distribution itself (analytic, the physics reference for glint); **OSOAA** (Chami et al. 2015, Opt. Express 23; coupled atmosphere-ocean successive-orders radiative transfer with a Cox-Munk rough surface and Case-1 water; GPL, run offline only, never linked) for top-of-atmosphere radiance over the sea; NOMAD in situ Rrs and chlorophyll pairs and the OC-CCI or OBPG Rrs climatology for colour; Jin et al. 2004 for albedo; NSIDC and the ERA5 snapshot for ice; Mitsuba 3 for explicit-wave scenes (rough dielectric plus homogeneous medium) when B2 lands.

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `ocean.glint_radiance_err` (physics): relative error of surface-leaving glint radiance (atmosphere transmittance off, direct sun only) integrated over each pixel footprint vs the Cox-Munk formula integrated numerically, for W = 2, 7, 12 m/s, sun zenith 10, 30, 60 deg, wind up, cross and diagonal to the sun | `bench/scenes/ocean/glint-700km` (camera at 700 km, nadir, uniform synthetic wind) | <= 2% mean, <= 5% p95 over glint pixels (provisional) | 3.1e-4 mean, 9.2e-4 p95 worst case (480 x 270, 2026-12-10) |
| `ocean.toa_radiance_err` (physics, end to end): TOA radiance at 440, 550, 680 nm over glint and off-glint ocean, chlorophyll 0.1 and 1 mg/m^3 | same scene with the atmosphere on, vs OSOAA (now: CPU composition `ocean-toa` scored by `tools/score_toa.py` against `bench/refs/public/ocean/osoaa_toa.json`; mean absolute relative error per class, p95 reported) | <= 10% off glint, <= 15% in glint (provisional) | **3.2% off glint (p95 8.5%, bias -0.1%), 2.7% in glint (p95 8.9%)** with the atmosphere's per-frame ground albedo at 0.06 (atmosphere-0008/0009, ADR 0016 Proposed; 2026-12-11, CPU). Was 32.4% / 21.3% with the 0.3 albedo the atmosphere assumed everywhere (still the default until the ocean supplies its albedo) |
| `ocean.rrs_vs_nomad` (physics, bio-optics): Rrs at 443, 547, 667 nm (matches the engine's 440, 550, 680 representative wavelengths) predicted from in situ chlorophyll vs measured Rrs | CPU unit bench over NOMAD Case-1 stations | median absolute percent difference <= 20% at 443 and 547, <= 50% at 667 | 19.7 / 21.6 / 67.9% (2026-12-10; 547 and 667 missed) |
| `ocean.rrs_vs_satellite` (data accuracy): rendered nadir Rrs from the June chlorophyll page vs the June Rrs climatology at the same points | 10,000 fixed open-ocean points, CPU evaluation of the shader model | median absolute percent difference <= 25% at 443 and 547; report bias | not measured |
| `ocean.albedo_err` (physics, energy): hemispherical integral of the water BRDF plus upwelling | CPU, sun zenith 0 to 80 deg, W 0 to 15 m/s, chlorophyll 0.1, vs Jin et al. 2004 | <= 0.005 absolute | 0.0058 to 60 deg, 0.013 to 80 deg (missed above 50 deg) |
| `ocean.ice_area_err` (data consistency): rendered ice area (sum of concentration x cell area) vs the snapshot's `siconc` integral; ice extent (cells >= 15%) vs NSIDC daily extent for the date | default snapshot, CPU over all cells | <= 1% vs snapshot; report difference vs NSIDC | not measured |
| `ocean.lod_radiance_delta` (consistency contract, from B2): mean radiance per 1 km block, explicit waves from 2 km vs statistical BRDF from 50 km, downsampled | `bench/scenes/water/lod-pair-ocean` (deferred with `ocean-0008`) | <= 3% mean | not applicable until B2 |
| `water.mss_vs_coxmunk` (physics, shared): mean square slope of the generated wave field plus BRDF residual vs Cox-Munk; and `sigma2_brdf >= 0` | CPU, W = 2 to 15 m/s, ocean and lake spectra | total within 5%; no negative residual | no negative residual (unit test); spectrum alone exceeds Cox-Munk, so total is Cox-Munk by construction |
| `pass.water` GPU ms p99 | `dive-orbit-to-grass` (B0 over the Pacific is the worst case), `valley-flyover` | <= 0.4 ms; combined with material resolve <= 1.5 ms | not measured |

Realism (from M3, after the human validation study research 04 requires): judged orbit views against NASA astronaut photographs of sun glint over the Pacific (public domain, evaluation only).

## Implementation (ocean-0002, ocean-0003)

Crate `stw-ocean` (`layers/ocean`), Slang module `shaders/water_surface.slang` (SPIR-V committed in `shaders/gen/`, rebuilt by `shaders/gen-shaders.sh`). Nothing runs in a frame yet: the `water.surface` pass is ocean-0005, so maturity stays M1.

| Piece | Where | Model |
|---|---|---|
| Glint BRDF | `brdf.rs`, `water_surface.slang` | Cox-Munk Gaussian slopes (clean and slick fits, blended by surfactant; each component floored at 1e-3), exact unpolarised Fresnel, height-correlated Smith with the Gaussian Lambda (erfc by the Numerical Recipes Chebyshev fit, same polynomial on CPU and GPU). Same operations in the same order on CPU (f32) and GPU |
| Energy compensation | `compensation.rs`, `ms_table.rs` (generated by `ocean-bench ms-table`) | Kulla-Conty style lobe D(mu_l) D(mu_v) / (2 pi M); D = slope-space albedo minus single-scattering BRDF albedo, tabulated 33 mu x 16 sigma2, looked up with the slope variance along each direction's azimuth. Near zero for steep incidence, so it does not touch the glint peak seen from orbit |
| Slope budget | `spectrum.rs` | Elfouhaily 1997 omnidirectional curvature spectrum and spreading; resolved share as a fraction of Cox-Munk (Decision 4 amendment) |
| References | `reference.rs`, `scene.rs` | Cox-Munk glint formula in angle form (f64, libm erfc), Gauss-Legendre hemispherical albedo, slope-space albedo, Jin et al. surface albedo fit |
| Bio-optics | `bio.rs`; Python twin `tools/bio_optics.py` (agrees to 1e-9, test) | a_w Pope and Fry 1997 (Smith and Baker 1981 outside 380 to 727.5 nm); bb_w Morel 1974 (b_sw = 0.00288 (lambda/500)^-4.32); a_ph Bricaud et al. 1998; CDOM Morel and Gentili 2009 (a_y(400) = 0.065 Chl^0.63, slope 0.018 /nm); bb_p Morel and Maritorena 2001; rrs = 0.0949 u + 0.0794 u^2 (Gordon et al. 1988); Rrs = 0.52 rrs / (1 - 1.7 rrs) (Lee et al. 2002); shallow water Lee et al. 1999 with the deep term replaced by the same rrs so the deep limit is exact |
| Upwelling LUT | `bio::bake_lut`, `upwelling_unpack` in Slang | 128 texels over log10 chl -2 to 2, `Rgba32Uint` = 8 f16: signed band Rrs x 100 for the three Rec.709 channels under the TSIS sun, plus band k = a + bb (attenuation-matched over 10 m) for the shallow term. One fetch per pixel |
| Bench | `src/bin/ocean-bench.rs` | `glint [--full]` (GPU), `albedo`, `nomad`, `colour`, `ms-table`; JSON to `$STW_DATA/derived/ocean/` |

**Results (2026-12-10).** Commands: `tools/gpu-lock --shared $T/release/ocean-bench glint [--full]`, `ocean-bench albedo|nomad|colour` with `T=/data/stw/cargo-target/ocean`.

- **CPU vs GPU BRDF** (`tests/gpu.rs`, 10^6 random wind 0 to 20 m/s, n 1.33 to 1.35, 20% with surfactant, l and v on the hemisphere): worst relative difference 6.2e-5 over the 717,419 samples above 1e-30 (the other 282,581 are below 1e-29 on both), RTX 4070 SUPER, driver 580.178.04; target 1e-3 met.
- **`ocean.glint_radiance_err`** (27 cases, 480 x 270, 4 x 4 f64 sub-samples per pixel in the reference, glint pixels = reference above 1% of the image peak): worst case mean 3.1e-4, worst case p95 9.2e-4 relative (targets 0.02 and 0.05: met). The full 1920 x 1080 run was not done (the GPU queue held the quick run for 80 min). Shadowing on vs off changes glint radiance by up to 1.9% p95 (W 12, sun 60 deg), so Smith matters at low sun and high wind. The test as specified mostly checks precision and algebra, not sampling: from 700 km a pixel is about 1.3 km at nadir while the glint is hundreds of km wide, so the formula hardly varies across a footprint. The sun's own 0.53 deg disc (not modelled, nor in the reference) matters more below about 1 m/s.
- **Energy check** (n = 1.3395, W 0 to 15 m/s, sun zenith 0 to 80 deg): single-scattering BRDF vs slope-space albedo within 0.002 only to 40 deg (W 15) and 60 deg (W <= 5); worst -0.053 (W 5, 80 deg). With the compensation lobe: worst 0.0011 over the whole range.
- **`ocean.albedo_err`** vs Jin et al. (surface direct fit, plus 0.006 for the water volume as Jin et al. give for broadband; ours: compensated BRDF plus pi Rrs weighted by the TSIS spectrum over 300 to 2725 nm, 0.0048 at chl 0.1): within 0.005 to 50 deg for all winds; worst 0.0058 at 60 deg (W 15), 0.0059 at 70 deg (W 7), -0.013 at 80 deg (W 15). **Target (0.005 to 80 deg) not met.** At 80 deg our surface albedo equals the slope-space single-reflection value, which itself is 0.010 to 0.012 below Jin's COART fit (whose own stated fit error is 3% relative, 0.006 at that albedo). The GRL 2004 paper's server was unreachable (sleet.larc.nasa.gov did not resolve); the coefficients used are from Jin, Charlock and Rutledge 2006 (AMS 12th Conf. Atmos. Radiation, paper 5.5, eq. 1), the same function Jin et al. 2011 and Seferian et al. 2018 use (checked: their p0..p6 are a 1.72x rescaling of the same fit).
- **`ocean.rrs_vs_nomad`** (NOMAD v2, ETOPO2 depth > 200 m, HPLC chl when present): median APD **19.7% at 443** (n 2,134, bias -1%), **21.6% at 547** (550/555 nm, n 1,591, bias -2%), **67.9% at 667** (665/670 nm, n 1,487, bias +63%). Held-out half (odd ids; model chosen on even ids among published variants): 20.0 / 22.7 / 68.2%. Targets: 443 met, 547 missed by 1.6 points, 667 missed. At 667 the data disagree with themselves: the 665 nm records (n 1,341) give 76% APD with the model too bright, the 670 nm records (n 146) give 38% with the model too dark, a factor of about 2 between the two measured sets at equal chlorophyll. The 665 set implies bb(665)/bb(555) = 0.35, steeper than pure seawater (0.45), which elastic scattering cannot produce; red Lw extrapolated from in-water profiles is the likely low bias. Not tuned away. Depth > 1000 m: 20.2 / 19.2 / 69.1%.
- **RGB vs spectral** (deep water, Delta u'v' of water-leaving radiance, 380 to 780 nm at 5 nm vs three-wavelength evaluation):

  | chl (mg/m^3) | 680/550/440 | 630/550/445 (atmosphere-0003 channels) | band LUT, TSIS sun | band LUT, 60 deg surface sun |
  |---|---|---|---|---|
  | 0.03 | 0.0053 | 0.0136 | 0.0000 | 0.0086 |
  | 0.3 | 0.0129 | 0.0164 | 0.0000 | 0.0028 |
  | 3 | 0.0058 | 0.0076 | 0.0000 | 0.0026 |

  Three wavelengths reach 0.013 (about 3 just-noticeable differences); the atmosphere's new 630/550/445 channels are worse for water at every chlorophyll. Clear water is outside the Rec.709 gamut (negative red band value), which a LUT of IOPs cannot represent; the LUT therefore stores signed band Rrs. Shallow water (5 to 20 m over a 0.3 albedo bottom) is not solved by any single band k: worst Delta u'v' 0.027 with the LUT, 0.028 with three wavelengths. Proposed for ocean-0005: a 2D (chl, depth) LUT of the band water-column and bottom terms (Rrs is linear in a spectrally flat bottom albedo).

**Data and licences** (raw files under `$STW_DATA/raw/ocean/`, sha256 in `src/tables.rs` and `bench/refs/public/ocean/`):

| Data | Use | Licence |
|---|---|---|
| Pope and Fry 1997 pure water absorption (omlc.org copy, `pope97.txt`) | engine input (embedded table) | published measurement, freely redistributed by OMLC; citation |
| Smith and Baker 1981 (omlc.org copy, `smith81.txt`) | engine input outside 380 to 727.5 nm | as above |
| Bricaud et al. 1998 A, E coefficients (`aph_bricaud_1998.txt`, from the BSD-3 `ocean-colour/ocpy` repository, same table as NASA OCSSW) | engine input | published coefficients; repository BSD-3-Clause |
| CIE 1931 2 deg colour matching functions (CVRL `ciexyz31_1.csv`) | colour integration | CIE standard data, free |
| TSIS-1 HSRS (Coddington et al. 2021; shared with `celestial`) | sun spectrum for band values and broadband albedo | NASA/LASP, free with citation (UNVERIFIED, as in celestial) |
| NOMAD v2.0 ALPHA (Werdell and Bailey 2005, SeaBASS) | evaluation only; 2,134-station subset at `$STW_DATA/refs/ocean/nomad_case1.csv`, not in git (lead decision 2026-12-10: no research-use data in the public repo); manifest with URL, licence, rows and sha256 in `bench/refs/public/ocean/nomad_case1.manifest.json`; rebuild with `tools/nomad_eval.py --write-subset` (reproduces the sha256) | "publicly available, research use only; acknowledge the individual data contributors and SeaBASS". `research` build profile only |
| Jin, Charlock and Rutledge 2006 (AMS paper, PDF in `raw/ocean/jin_2006/`) | evaluation only (coefficients in code) | coefficients are published facts; PDF not redistributed |

No satellite reflectance was used (no `ocean.rrs_vs_satellite` run yet: that needs the chlorophyll climatology of ocean-0004).

## OSOAA top-of-atmosphere reference (ocean-0006)

**Reference.** [`tools/osoaa_ref.py`](tools/osoaa_ref.py) (`prep`, `check`, `run`, `assemble`) drives OSOAA V2.0 (CNES, GitHub commit 8e4914f, 2025-04-03; GPLv3, built under `$STW_DATA/tools/osoaa/` and run as an external program, never linked). 738 runs: 380 to 780 nm every 10 nm (440, 550, 680 included), sun zenith 10 / 30 / 60, W 2 / 7 / 12 m/s, chlorophyll 0.1 / 1; each run gives view zenith 0 to 70 every 5 deg at relative azimuth 0 to 180 every 15 deg. Output [`bench/refs/public/ocean/osoaa_toa.json`](../../bench/refs/public/ocean/osoaa_toa.json) (2.65 MB): I = pi L / E0 at TOA and just above the surface, plus every input per wavelength (Rayleigh and aerosol optical depth, SSA, g, scale heights, O3+NO2 depth, water a, b_w, b_p, bb_p). Derived input files (aerosol phase matrices) stay under `$STW_DATA/refs/ocean/osoaa/` with sha256 in [`osoaa_inputs.manifest.json`](../../bench/refs/public/ocean/osoaa_inputs.manifest.json). About 75 min on 8 cores.

- Atmosphere: the atmosphere-0002 reference at sea level. Rayleigh optical depth from libRadtran afglms (0.2432 / 0.0973 / 0.0411 at 440 / 550 / 680), OPAC continental clean scaled to AOD 0.082 at 550 nm. OSOAA's own aerosol models cannot express OPAC, so the column phase matrix is mixed from libRadtran's OPAC Mie tables (each 100 m layer at its afglms humidity) and given as external data, with libRadtran's column AOD and SSA (SSA 0.954 / 0.947 / 0.939, g 0.711 / 0.698 / 0.682). OSOAA has no gas absorption: the scorer applies two-way O3+NO2 transmittance to the reference.
- Surface: OSOAA's isotropic Cox-Munk (sigma^2 = 0.003 + 0.00512 W), no shadowing, no foam, n = 1.34. Water: Case 1, OSOAA's phytoplankton model with this layer's CDOM law, 200 m deep, black bottom. Vector RT, plane-parallel.
- **Setup check** (`osoaa_ref.py check`, [`osoaa_glint_check.json`](../../bench/refs/public/ocean/osoaa_glint_check.json)): surface-only OSOAA (Rayleigh depth 0.001 because OSOAA returns NaN with none, black water at 750 nm) vs analytic Cox-Munk times the direct transmittance: +0.19, +0.32, +0.11, +0.59, +0.03% at 5 geometries (criterion 2%). The always-positive residual is that thin Rayleigh layer's own path radiance.
- Pitfalls found: OSOAA writes 150 MB scratch files into its working directory, so parallel runs need separate directories (a shared one corrupted a cached surface matrix silently; all cases using it were recomputed). It needs `OUTPUT_GAUSS_ANGLES=0` as the first line of a user angle file. External aerosol data need Waref equal to the wavelength and at most 200 angles.

**Scoring** ([`tools/score_toa.py`](tools/score_toa.py) `CANDIDATE.json`): candidate I_toa on the same axes at 440 / 550 / 680. Each sample is classed by the glint share of the reference, f = (analytic Cox-Munk glint x direct transmittance) / I_ref: in glint f >= 0.1, off glint f < 0.01, transition between (reported, not gated). Gate: mean absolute relative error per class (10% off glint, 15% in glint); p95, bias, per wavelength and the 10 worst samples are reported. The spec did not say mean or p95; mean is used here (lead decision below).

**First measurement** ([`src/bin/ocean-toa.rs`](src/bin/ocean-toa.rs), CPU, 30 s): L_toa = path radiance (`stw_atmosphere::model::sky_radiance` from 2000 km looking down, its surface albedo zeroed) + T_view x [sun T_sun cos(sza) x (glint + compensation lobe) + Fresnel x sky radiance from the mirror direction + Rrs x Ed], Ed = direct + 16 x 24 quadrature of the sky. Isotropic slopes and n 1.34 to match OSOAA; atmosphere at the 680 / 550 / 440 fit of `derived_params.json`. 10,530 samples (5,474 off glint, 3,499 in glint).

| Variant | Off glint mean (p95, bias) | In glint mean (p95, bias) | Verdict |
|---|---|---|---|
| Engine as shipped (multiple-scattering LUT ground albedo 0.3) | 32.4% (71.7%, +32.3%) | 21.3% (43.9%, +21.0%) | FAIL |
| Ground albedo 0.06 in the multiple-scattering LUT | 6.7% (14.4%, +4.9%) | 4.2% (9.3%, +2.9%) | PASS (mean), p95 off glint above 10% |
| Same, water IOPs set to OSOAA's | 6.1% (13.8%, +4.1%) | 3.6% (8.6%, +2.2%) | PASS (mean) |
| atmosphere-0008/0009: albedo 0.06 per frame, MS LUT 64x32x2 quadratic, delta-M sky, real-phase MS (`ground_hit` off, LUTs built once) | 3.2% (8.5%, -0.1%) | 2.7% (8.9%, +0.3%) | PASS (mean and p95) |
| Same, default albedo 0.3 | 26.3% (59.1%, +26.2%) | 17.9% (38.3%, +17.6%) | FAIL |

- The engine's sky is too bright over the sea because its multiple-scattering LUT is built for a 0.3 albedo ground; over water (albedo about 0.06) it puts off-glint TOA radiance 21% (440) to 46% (680) above OSOAA, against 4 to 6% with albedo 0.06. This is an atmosphere-layer parameter, not an ocean bug: the fix needs either a per-surface albedo in the LUT or a second LUT for water (atmosphere contract change).
- With albedo 0.06 the error grows with view zenith (3.8% mean at 0 to 30 deg, 7.0% at 35 to 55, 8.9% at 60 to 70) and is largest at 680 nm, sun 60, view 70 (+37%). Not yet isolated; candidates: LUT resolution at grazing angles, scalar vs vector RT, spherical vs plane-parallel.
- Swapping in OSOAA's own water IOPs changes the score by 0.6 points: the water model is not the limit at TOA.
- Chart: `gallery/2026-12-11/531-ocean-osoaa-toa-reference.png`.
- atmosphere-0008/0009 (2026-12-11): with the albedo split alone (old sky model) 6.5% off glint (p95 14.0%), 5.4% in glint; the twilight/horizon fixes of 0009 (delta-M, real-phase first scattering in the MS LUT) bring it to 3.2% / 2.7%, per wavelength 2.7, 2.6, 4.3% off glint at 440, 550, 680 nm. OSOAA is an independent check on those sky changes. The ocean must now supply its diffuse albedo (0.06) to the atmosphere per frame (`SkyFrameInput::ground_albedo`).

**Not answered:** Q8 (Gram-Charlier) needs a skewed surface and OSOAA only has the isotropic Gaussian; Q11 (albedo above 70 deg) needs OSOAA hemispheric fluxes, not run.

## Reference material for evaluation

- Cox and Munk, "Measurement of the roughness of the sea surface from photographs of the sun's glitter", JOSA 44(11), 838-850, 1954. Breon and Henriot, "Spaceborne observations of ocean glint reflectance and modeling of wave slope distributions", JGR 111, C06005, 2006.
- Bruneton, Neyret and Holzschuch, "Real-time Realistic Ocean Lighting using Seamless Transitions from Geometry to BRDF", Computer Graphics Forum 29(2) (Eurographics 2010): https://hal.inria.fr/inria-00443630 (the slope-budget idea of Decision 4).
- Dupuy and Bruneton, "Real-time Animation and Rendering of Ocean Whitecaps", SIGGRAPH Asia 2012 Technical Briefs.
- Tessendorf, "Simulating Ocean Water", SIGGRAPH 2001 course notes. Horvath, "Empirical Directional Wave Spectra for Computer Graphics", DigiPro 2015.
- Hasselmann et al. 1973 (JONSWAP), Dtsch. Hydrogr. Z. Suppl. A 8(12). Pierson and Moskowitz 1964, JGR 69. Hasselmann, Dunckel and Ewing 1980, JPO 10 (directional spreading). Elfouhaily, Chapron, Katsaros and Vandemark 1997, "A unified directional spectrum for long and short wind-driven waves", JGR 102(C7). Bouws et al. 1985 (TMA), JGR 90.
- Olano and Baker, "LEAN Mapping", I3D 2010 (slope-variance filtering).
- Jeschke, Skrivan, Muller-Fischer, Chentanez, Macklin and Wojtan, "Water Surface Wavelets", ACM TOG 37(4), 2018.
- Monahan and O'Muircheartaigh 1980, JPO 10. Koepke 1984, Appl. Opt. 23.
- Pope and Fry 1997, Appl. Opt. 36. Morel and Maritorena 2001, JGR 106. Lee, Carder, Mobley, Steward and Patch 1999, Appl. Opt. 38 (shallow water). Lee, Carder and Arnone 2002, Appl. Opt. 41 (QAA). Mobley, "Light and Water" (1994) and the Ocean Optics Web Book.
- Jin, Charlock, Smith and Rutledge 2004, "A parameterization of ocean surface albedo", GRL 31, L22301. Payne 1972, J. Atmos. Sci. 29. Perovich et al. 2002, JGR 107(C10).
- Chami et al. 2015, "OSOAA: a vector radiative transfer model of coupled atmosphere-ocean system", Opt. Express 23.
- Data: GEBCO 2026 grid (public domain, citation requested): https://www.gebco.net ; ERA5 single levels and wave fields (CC BY 4.0): https://cds.climate.copernicus.eu ; ESA OC-CCI chlorophyll and Rrs (CC BY 4.0, to be confirmed): https://www.oceancolour.org ; NASA OBPG MODIS-Aqua L3 (NASA open data): https://oceancolor.gsfc.nasa.gov ; NOMAD (Werdell and Bailey 2005, RSE 98); NSIDC Sea Ice Index G02135 v4 (evaluation): https://nsidc.org/data/g02135 ; Copernicus DEM Water Body Mask and ESA WorldCover water class (coastline evaluation).
- Evaluation photographs (never engine inputs): NASA astronaut photography of sun glint, slicks and sea ice (public domain).

## Open questions

1. **Budget sub-line.** `pass.water` <= 0.4 ms inside the 1.5 ms Material resolve line, argued from spatial exclusivity of water and land pixels. Lead's decision on `bench/budgets.toml`; no frame-plan change.
2. **Water surface geometry.** The water surface needs clusters (a second height field: geoid plus level plus waves) selected like terrain. Contract request to `terrain`: let selection and `terrain_vertex` take a height provider, or publish a sibling `water_vertex` path. Contract request to `render-core`: rasterize water clusters as a late group and expose `vis.depth_solid` (depth before water) so the water pass knows the bed depth while aerial perspective and clouds use the water surface depth. Both are cross-layer and need the owners' agreement (ADR if they change contracts).
3. **Reflections of land and cloud in the sea.** At B0-B1 the reflected sky comes from `atmosphere` and `clouds` sky views, which is enough far from coasts. Near coasts (deferred) and on lakes, terrain reflections need screen-space reflection plus a fallback; see `water-lakes` Open questions (shared request to `lighting-gi`).
4. **Natural Present coasts and chlorophyll.** Present-day eutrophication raises coastal chlorophyll; land reclamation (Palm Jumeirah about 5 km, 13 px from 400 km; Singapore; Hong Kong airport) and dikes (Netherlands polders) are human. The coverage flood fill removes polders only if the pipeline removes the dikes first. Owner call on how far to go at M2; proposal: polders and large reclamations yes (visible from orbit), eutrophication no (no defensible baseline data).
5. **Tides and mean dynamic topography.** Open-ocean tides (about 1 m) and dynamic topography (about +-1 m) are invisible at B0-B1. Intertidal flats (Wadden Sea, Bay of Fundy) are visible from orbit; tide models (FES2014, TPXO, GOT) have mixed licences. Deferred with B2-B3.
6. **Anthropogenic sea-ice loss.** 1991 to 2020 Arctic ice is lower than a pre-industrial world. ADR 0004 accepts 1991 to 2020 climate, so the snapshot's ice stays. A `pre-industrial` toggle belongs to `time-slider`.
7. **RGB vs spectral.** Measured (ocean-0003, Implementation above): three wavelengths 680/550/440 err by up to Delta u'v' 0.013 in deep water; 630/550/445 by up to 0.018. The signed band LUT is exact in deep water under the TSIS sun and within 0.009 under a reddened 60 deg surface sun. Shallow water needs the 2D (chl, depth) LUT (ocean-0005). Since `atmosphere` moved its channels to 630/550/445, the water pass must not reuse the atmosphere's wavelengths for IOPs: it uses band values, which are independent of the channel choice.
8. **Gram-Charlier glint asymmetry.** Cox-Munk's skewness terms shift the glint centre downwind by a few degrees at high wind. M2 uses the Gaussian; the metric will say if the skewed form is needed. (Not measured in ocean-0002: `glint_radiance_err` compares the Gaussian with itself. ocean-0006 cannot settle it either: OSOAA's surface is the isotropic Gaussian; POLDER or MODIS glint data can.)
9. **Contract change for `water-lakes`.** `slope_variance_resolved` now returns the resolved share as a fraction of Cox-Munk (vec2), and the explicit-wave generator must scale amplitudes by the same factor (Decision 4 amendment). `water_upwelling` became `upwelling_unpack` plus `water_upwelling_rrs` over a LUT of band Rrs and k instead of raw IOPs. Neither has a consumer yet. The Decision 4 amendment was accepted by the lead on 2026-12-10; water-lakes must follow it when it implements waves.
10. **NOMAD red band.** The 665 and 670 nm NOMAD records disagree by about 2x; `ocean.rrs_vs_nomad` at 667 cannot pass with the 665 records as they are. Options: define the metric on the 670 records (38%), add a quality screen (Rrs(665)/Rrs(555) above the pure-seawater bound), or replace NOMAD with a newer above-water set (e.g. AERONET-OC, licence to check).
11. **Albedo above 70 deg.** The single-reflection slope-space albedo sits 0.010 to 0.012 below Jin et al.'s COART fit at 80 deg and 7 to 15 m/s. Either COART counts multiple surface reflections the compensation lobe does not, or the shadowing conventions differ. OSOAA can settle it (its surface has no shadowing); not run in ocean-0006, which produced radiances only.

## Log

- 2026-12-10: spec written (claude-agent-water). Decisions: M2 ocean is the statistical B0-B1 representation only (explicit FFT waves, surf and coast deferred: never resolved on The Dive's path); one shared water-surface renderer (`water_surface` module, `water.surface` pass) for ocean and lakes, owned here; wind, sea ice and waves from the clouds' ERA5 day, chlorophyll from a monthly climatology, satellite Rrs only as a reference; one slope budget split between geometry and BRDF (Bruneton 2010) with Elfouhaily short waves so the spectrum never exceeds Cox-Munk. Measured here: 1991 to 2020 NSIDC median extents. Budget: `pass.water` 0.4 ms inside Material resolve (proposed). Tasks ocean-0002 to 0008 (0008 deferred). M0 to M1.
- 2026-12-10: ocean-0002 and ocean-0003 implemented (claude-agent-ocean). Crate `stw-ocean`: Cox-Munk glint BRDF on CPU and Slang with an energy compensation lobe, slope budget, Case-1 bio-optical model with Lee 1999 shallow water, signed band-Rrs LUT, `ocean-bench`. Measured: spec glint numbers 4.7% low (Fresnel at normal instead of facet incidence; corrected); Decision 4's "Elfouhaily never exceeds Cox-Munk" false (amended: resolved share as a fraction of Cox-Munk); NOMAD 19.7 / 21.6 / 67.9% at 443 / 547 / 667; albedo vs Jin within 0.005 to 50 deg, 0.013 at 80 deg; RGB vs spectral up to 0.013 Delta u'v' with three wavelengths, 0 with the band LUT in deep water. Maturity stays M1 (no frame pass yet). Experiments in `experiments.jsonl`.
- 2026-12-11: ocean-0006 (claude-agent-waterref). OSOAA V2.0 TOA reference: 738 runs (380 to 780 nm, 3 suns, 3 winds, 2 chlorophylls, 15 x 13 view directions) with the atmosphere-0002 sea-level atmosphere, in `bench/refs/public/ocean/osoaa_toa.json` (2.65 MB); setup check vs analytic Cox-Munk within 0.6% at 5 geometries. Scorer `tools/score_toa.py` and engine composition `ocean-toa`. First `ocean.toa_radiance_err`: FAIL as shipped (32% off glint, 21% in glint) because the atmosphere's multiple-scattering LUT assumes ground albedo 0.3; with 0.06 it passes on the mean (6.7% / 4.2%, p95 14% / 9%). Water IOPs are not the limit (0.6 points). Maturity unchanged (M1).
- 2026-12-24: orbit lane, for ocean-0009 (still open). The terrain stand-in for the sea (`layers/terrain/shaders/terrain.slang`, `sea_glint`) now has open-water colour (0.006, 0.017, 0.040) and a Cox-Munk glint: slope variance 0.003 + 0.00512 W, median wind 8 m/s varied over 900, 270 and 80 km by planet-fixed noise. No chlorophyll, geoid surface, whitecaps or sky reflection. Remove it when this layer draws the ocean.
