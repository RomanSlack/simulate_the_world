# Layer: Atmosphere (`atmosphere`)

**Maturity:** M1 (Specced)
**Bands:** all (B0 to B6)
**Depends on:** `celestial` (sun direction, top-of-atmosphere solar irradiance), `core-coords` (camera position, planet frame), `planet-shape` (ellipsoid), `render-core` (frame graph, `vis.depth`, `color.hdr`), `terrain` (mean ground albedo, optional)
**Depended on by:** `lighting-gi` (sun radiance at a point, sky irradiance), `clouds` (transmittance, aerial perspective), `water-lakes` and `ocean` (sky reflection), `camera-optics` (scene luminance for exposure), `bench` (sky radiance test)

## Purpose

Clear-air light transport: Rayleigh and aerosol (Mie) scattering and ozone absorption, from the view of the whole planet's limb down to the sky seen from a blade of grass. It produces the sky, aerial perspective (haze over distance), and the sunlight and skylight that reach any point. It is **not** responsible for clouds and fog banks (`clouds`, `weather`), the sun and moon discs and stars (`celestial`), surface lighting and shadows (`lighting-gi`), or exposure and tone mapping (`camera-optics`).

## What reality looks like

| Quantity | Value | Source |
|---|---|---|
| Rayleigh scattering at sea level (680, 550, 440 nm) | 5.802, 13.558, 33.1 x 10^-6 /m; scale height 8 km | Bruneton 2017 reference implementation; Hillaire 2020 (same constants) |
| Aerosol (Mie) extinction at the ground | 4.44 x 10^-6 /m (scattering 3.996 x 10^-6, single-scattering albedo 0.9); scale height 1.2 km; phase asymmetry g = 0.8 | Bruneton 2017; Hillaire 2020 |
| Ozone absorption (680, 550, 440 nm) | 0.650, 1.881, 0.085 x 10^-6 /m at peak; tent profile from 10 to 40 km, peak at 25 km | Bruneton 2017; Hillaire 2020 |
| Top of the modelled atmosphere | 100 km above the surface (Hillaire) or 60 km (Bruneton) | same |
| Rayleigh vertical optical depth at 550 nm | about 0.097 at sea level; about 0.083 at the valley floor (1,300 m, pressure 86.7 kPa, ratio 0.855) | Bodhaine et al. 1999, J. Atmos. Oceanic Technol. 16; US Standard Atmosphere 1976 |
| Solar irradiance at the top of the atmosphere | 1,360.8 +/- 0.5 W/m^2 | Kopp and Lean 2011, GRL 38 |
| Sun angular diameter | about 0.53 deg | standard (owned by `celestial`) |
| Maximum visual range, pure Rayleigh air | about 290 km at sea level, 340 km at 1,300 m (Koschmieder: 3.912 / extinction at 550 nm) | arithmetic from the constants above |
| Visual range with the aerosol above | about 245 km at the valley floor, assuming the aerosol scale height is measured from the local ground (total extinction 1.6 x 10^-5 /m at 550 nm). Measured from sea level, as in the reference papers, the aerosol at 1,300 m drops to a third and the range rises to about 300 km | arithmetic; consistent with clean western-US natural visual range of roughly 150 to 250 km (IMPROVE network; exact natural-conditions figure UNVERIFIED) |
| Haze over distance, horizontal at 1,300 m, 550 nm, ground-relative aerosol | transmittance 0.73 at 20 km (valley floor to the Wasatch crest), 0.45 at 50 km (across the Great Salt Lake), 0.98 at 1 km, 0.998 at 100 m | Beer-Lambert with the constants above |
| Limb from orbit | tangent path through one scale height is about 565 km long (sqrt(2 pi R H), R = 6,371 km, H = 8 km), which is why the atmosphere shows as a thin bright band | Chapman grazing-incidence geometry |
| Twilight | civil to sun -6 deg, nautical -12 deg, astronomical -18 deg; Earth's shadow and the Belt of Venus visible opposite the sun at civil twilight | standard definitions |
| Natural aerosol, not today's | Today's Salt Lake winter inversions are partly anthropogenic PM2.5. The Natural Present baseline (ADR 0004) has dust from playas, lake salt, and wildfire smoke, but no urban pollution. Proposed background AOD at 550 nm: 0.05 to 0.10 (remote continental). | ADR 0004; AOD range UNVERIFIED, pinned by task atmosphere-0002 |

Geometric fact that matters for the implementation: Earth's geocentric radius is 6,378.1 km at the equator and 6,356.8 km at the poles (WGS84), and about 6,369 km at Salt Lake's latitude. The reference papers use a sphere of 6,360 km. A fixed sphere would put the valley floor at the wrong altitude by up to 20 km and misplace the limb. See Representation.

## Representation per scale band

The method is Hillaire 2020 (LUT-based, ground to space, multiple-scattering LUT), with Bruneton 2017 as the reference path. Both are proven (research 02 section 6).

| Band | What the atmosphere does here | Representation | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Planet limb, blue shell, terminator reddening; whole-disc aerial perspective on the ground | Per-pixel ray march through the transmittance and multiple-scattering LUTs (the camera is outside or high in the atmosphere, so the sky-view LUT and froxels do not apply) | When the camera drops below the atmosphere top (100 km) the sky switches to the sky-view LUT; both paths evaluate the same integral, so the switch is checked as a metric (`atmosphere.lut_switch_delta`) |
| B1 (200 to 10 km) | Aerial perspective dominates the look of terrain: valleys fade blue, distant ranges flatten | Sky-view LUT (192 x 108) for sky pixels; aerial-perspective froxel volume (32 x 32 x 32, slices to 128 km) for geometry; per-pixel ray march beyond 128 km | none: froxel and ray-march agree at the 128 km seam by construction (same integral); checked by `atmosphere.ap_transmittance_err` |
| B2 (10 to 1 km) | The Wasatch at 20 km has about 27% extinction; haze carries depth | same | none |
| B3 (1 km to 100 m) | Faint haze (2% extinction at 1 km) | same; froxel volume covers it | none |
| B4 (100 m to 1 m) | Aerial perspective under 0.2%: invisible. The atmosphere is now only a light source | Sun radiance at a point (transmittance LUT) and sky irradiance (9-coefficient spherical harmonics of the sky-view LUT, updated each frame) for `lighting-gi` | none: aerial perspective goes to zero physically, nothing is switched off |
| B5 (1 m to 1 mm) | Light source only | same SH and sun radiance | none |
| B6 (1 mm to 10 um) | Light source only (illumination under the "microscope" is still sun plus sky unless `camera-optics` adds transmitted light) | same | terminal |

**Planet shape.** The LUTs assume a sphere. Each frame the atmosphere uses a sphere whose radius is the WGS84 geocentric radius at the camera's nadir and whose centre lies on the ellipsoid normal through the nadir, so altitudes near the camera are exact. For B0 views of the whole disc the residual error at the far limb is up to the polar-equatorial difference (21 km); its visible effect is measured by `atmosphere.limb_profile_err` and is an open question.

## Inputs

- `celestial`: sun direction in ECEF (unit f64, converted to camera-relative f32), solar irradiance at the top of the atmosphere per RGB channel (from the solar spectrum integrated against the RGB convention below), later the moon.
- `core-coords` / `flight-camera`: camera position (f64 ECEF) and height above the ellipsoid.
- `planet-shape`: geocentric radius and ellipsoid normal at a latitude.
- `render-core`: `vis.depth` (reversed-Z), `color.hdr`, `frame.uniforms` (including `pre_exposure`).
- `terrain` (optional at M2): mean ground albedo under the camera for the multiple-scattering LUT; constant 0.3 until provided.
- `weather` (later): aerosol optical depth field; constant `AtmosphereParams` until then.

## Outputs (contract)

**Units and colour convention.** Radiance in W m^-2 sr^-1 per channel of linear Rec.709/sRGB primaries, obtained by integrating spectral radiance against the CIE 1931 2 deg colour matching functions and converting XYZ to linear Rec.709. The real-time model evaluates three representative wavelengths (680, 550, 440 nm, as Hillaire and Bruneton do). The error this causes is measured against the spectral reference, not assumed away. Values written to `color.hdr` are multiplied by `pre_exposure`.

CPU side:

```rust
pub struct AtmosphereParams {       // versioned; a change is a world change (determinism hash)
    pub version: u32,
    pub top_height_m: f32,          // 100_000
    pub rayleigh_scattering: [f32; 3], pub rayleigh_scale_height_m: f32,
    pub mie_scattering: [f32; 3], pub mie_extinction: [f32; 3], pub mie_scale_height_m: f32, pub mie_g: f32,
    pub ozone_absorption: [f32; 3], pub ozone_peak_m: f32, pub ozone_half_width_m: f32,
    pub ground_albedo: [f32; 3],
}
pub fn sun_radiance_at(pos: WorldPos, sun_dir: DVec3, p: &AtmosphereParams) -> [f32; 3]; // CPU, for exposure and tests
pub fn transmittance(pos: WorldPos, dir: DVec3, p: &AtmosphereParams) -> [f32; 3];      // CPU, numerically integrated
```

GPU resources (registered with `render-core`, readable by any pass after `atmosphere.lut` and `atmosphere.sky`):

| Resource | Format | Parameterisation | Updated |
|---|---|---|---|
| `atmosphere.transmittance_lut` | 256 x 64 `Rgba16Float` | (height, cos view zenith), Bruneton/Hillaire mapping | when `AtmosphereParams` change |
| `atmosphere.multiscatter_lut` | 32 x 32 `Rgba16Float` | (height, cos sun zenith) | when params change |
| `atmosphere.sky_view_lut` | 192 x 108 `Rgba16Float` | (azimuth, non-linear elevation) around the camera | every frame |
| `atmosphere.ap_volume` | 32 x 32 x 32 `Rgba16Float` | froxels over the view frustum, slices to 128 km; rgb = in-scattered radiance, a = mean transmittance | every frame |
| `atmosphere.sky_sh9` | storage buffer, 9 x `vec3<f32>` | sky irradiance as SH9 at the camera | every frame |

Shader module `atmosphere` (Slang) exports: `transmittance_to_top(height, cos_zenith)`, `sun_radiance(pos_rel_camera)`, `sky_irradiance(normal)`, `apply_aerial_perspective(radiance, pixel, depth)`, `sky_radiance(view_dir)`. Clouds and water call these instead of re-implementing scattering.

Passes: `atmosphere.lut` (transmittance and multiple scattering, skipped when params are unchanged), `atmosphere.sky` (sky-view LUT, froxel volume, SH9), `atmosphere.composite` (sky pixels plus aerial perspective applied to `color.hdr` where depth is valid, full screen, one dispatch).

## Budgets

- GPU time: **0.5 ms** at the worst point of The Dive (ARCHITECTURE.md section 6 line "Atmosphere + aerial perspective"). Layer target 0.4 ms, leaving 0.1 ms margin. Basis: Hillaire's slides report about 0.31 ms total on a GTX 1080 (research 02 section 6, attribution slightly ambiguous). The 4070 SUPER has several times the 1080's shader throughput (8.9 vs 35.5 nominal FP32 TFLOPS; Ada's figure counts dual issue, so the real gain is smaller), so 0.4 ms at 1080p leaves room. Expected worst point: B0 orbit views, where every planet pixel ray-marches.
- Split (provisional): `atmosphere.lut` 0 ms on normal frames (about 0.05 ms when params change), `atmosphere.sky` 0.1 ms, `atmosphere.composite` 0.25 ms at 1080p.
- VRAM: under 2 MB (all LUTs above sum to about 0.5 MB).
- Disk: 0 (LUTs are generated). Reference tables for the bench (libRadtran output) live in `bench/refs/public/atmosphere/`, under 10 MB.

## Metrics

The physics test against a reference is the primary metric. The reference is **libRadtran** (uvspec), run once offline by the bench and committed as tables; **MYSTIC** (libRadtran's Monte Carlo solver, fully spherical geometry) is used for limb and low-sun cases, because DISORT's pseudo-spherical correction treats only the direct beam and is unreliable for near-horizon views and twilight. Bruneton 2017 run spectrally (more than 3 wavelengths) is the cheaper cross-check and measures the RGB-vs-spectral error by itself.

Reference setup for the sky-dome scene: observer at 1,300 m on the Salt Lake Valley floor (40.70 N, 111.96 W), atmosphere profile `afglms` (mid-latitude summer), aerosol: libRadtran default rural profile scaled to the background AOD fixed by atmosphere-0002, ground albedo 0.3 Lambertian, wavelengths 380 to 780 nm in 5 nm steps, converted to Rec.709 radiance as in the contract. Sun elevations: -4, 2, 5, 15, 30, 60 deg. View grid: zenith 0 to 90 deg in 5 deg steps, relative azimuth 0 to 180 deg in 15 deg steps.

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `atmosphere.sky_radiance_rmse` (physics): relative RMSE of luminance over the view grid, plus mean chromaticity error Delta u'v' | `bench/scenes/atmosphere/sky-dome-slc`, sun elevations >= 5 deg, vs libRadtran DISORT 16 streams | luminance <= 10%, Delta u'v' <= 0.01 (provisional: tightened to 2x measured noise after the first run) | not measured |
| `atmosphere.twilight_radiance_rmse` (physics) | same scene, sun -4 and 2 deg, vs MYSTIC | luminance <= 25% (provisional) | not measured |
| `atmosphere.transmittance_err` (physics, numerics) | 1,000 random (height, direction) pairs: LUT vs CPU numerical integration with 10,000 steps | max relative error <= 0.5% | not measured |
| `atmosphere.ground_irradiance_err` (physics): direct plus diffuse horizontal irradiance | `sky-dome-slc`, sun 15, 30, 60 deg, vs libRadtran `edir + edn` | <= 5% | not measured |
| `atmosphere.limb_profile_err` (physics): radiance along a vertical cut through the limb | `bench/scenes/atmosphere/limb-400km` (camera at 400 km over 40.7 N), vs MYSTIC spherical | <= 20% RMSE (provisional) | not measured |
| `atmosphere.lut_switch_delta`: radiance jump when the camera crosses 100 km | `dive-orbit-to-valley` around the crossing frame | <= 1% mean, no visible step (temporal FLIP <= noise) | not measured |
| `pass.atmosphere` GPU ms p99 (sum of the three passes) | `dive-orbit-to-valley`, `stress-1000mph-100m` | <= 0.5 ms | not measured |

Realism (from M3): `sky.patch_kid_far` on photo-matched views (research 04 section 6), only after the human validation study.

## Reference material for evaluation

- Hillaire, "A Scalable and Production Ready Sky and Atmosphere Rendering Technique", EGSR 2020, CGF 39(4): https://diglib.eg.org/handle/10.1111/cgf14050 ; slides: https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf
- Bruneton, "Precomputed Atmospheric Scattering: a New Implementation" (2017, BSD licence), with spectral option: https://ebruneton.github.io/precomputed_atmospheric_scattering/
- Bruneton, "A Qualitative and Quantitative Evaluation of 8 Clear Sky Models" (2016), compares models with libRadtran and measurements: https://arxiv.org/abs/1612.04336 , code: https://github.com/ebruneton/clear-sky-models
- libRadtran (uvspec, DISORT, MYSTIC; GPL, used offline only, never linked): https://www.libradtran.org
- Prague Sky Model (fitted to libRadtran, includes observer altitude): https://cgg.mff.cuni.cz/publications/prague-sky-model
- Bodhaine et al. 1999, "On Rayleigh optical depth calculations", J. Atmos. Oceanic Technol. 16, 1854-1861.
- Kopp and Lean 2011, "A new, lower value of total solar irradiance", Geophys. Res. Lett. 38, L01706.
- Calibrated HDR sky photographs (Laval HDR sky database; licence UNVERIFIED) for the later realism check, evaluation only.

## Open questions

1. **Which aerosol?** Research 04 says "run libRadtran at Salt Lake altitude/aerosol". Today's measured Salt Lake aerosol includes urban pollution, which ADR 0004's humans-removed world excludes. This spec proposes a natural background AOD of 0.05 to 0.10 at 550 nm; the exact value and season need a source (atmosphere-0002).
2. **RGB vs spectral (ARCHITECTURE.md open question 8).** The atmosphere is where RGB hurts most (Rayleigh goes as wavelength^-4; sunset colours depend on the spectrum). Measure first: Bruneton's spectral path vs its 3-wavelength path gives the error with no engine work. If twilight error dominates `atmosphere.twilight_radiance_rmse`, consider 4 to 6 wavelengths in the LUTs (cheap: they are tiny).
3. **Ellipsoid vs sphere** for whole-disc views. The per-frame nadir sphere is exact near the camera and wrong by up to 21 km at the far limb. Is that visible? `atmosphere.limb_profile_err` will tell.
4. **Ozone and the blue hour.** Ozone's Chappuis band is what keeps the twilight zenith blue. It is in the model but only at three wavelengths; check in the twilight metric.
5. **Thresholds are provisional.** 10% luminance RMSE is a starting gate, not a goal: Hillaire reports close agreement with path tracing for Earth-like atmospheres, so the real error after the first measurement should be lower. Tighten to 2x measured noise once a baseline exists.
6. **Aerosol height reference.** Hillaire and Bruneton measure the aerosol profile from the planet's bottom radius (sea level). Real boundary-layer aerosol follows the terrain. At the valley floor the two choices differ by 3x in aerosol extinction (visual range 245 vs 300 km). Proposed: aerosol density as a function of height above the local terrain (from a coarse terrain height field), sea level for Rayleigh and ozone. Costs one extra texture lookup in the LUT passes; decide with atmosphere-0002's data.
7. **Polarisation** is ignored. Real skies are strongly polarised 90 deg from the sun; only matters if `camera-optics` ever simulates a polariser or `water-lakes` reflections need it.

## Log

- 2026-12-10: spec written (claude-agent-specs-b). Physics test against libRadtran and MYSTIC defined; budget 0.5 ms (target 0.4). M0 to M1.
