# Layer: Atmosphere (`atmosphere`)

**Maturity:** M1 (Specced)
**Bands:** all (B0 to B6)
**Depends on:** `celestial` (sun direction, top-of-atmosphere solar irradiance), `core-coords` (camera position, planet frame), `planet-shape` (ellipsoid), `render-core` (frame graph, `vis.depth`, `color.hdr`), `terrain`, `ocean`, `water-lakes` (regional ground albedo per frame, optional; ADR 0016)
**Depended on by:** `lighting-gi` (sun radiance at a point, sky irradiance), `clouds` (transmittance, aerial perspective), `water-lakes` and `ocean` (sky reflection), `camera-optics` (scene luminance for exposure), `bench` (sky radiance test)

## Purpose

Clear-air light transport: Rayleigh and aerosol (Mie) scattering and ozone absorption, from the view of the whole planet's limb down to the sky seen from a blade of grass. It produces the sky, aerial perspective (haze over distance), and the sunlight and skylight that reach any point. It is **not** responsible for clouds and fog banks (`clouds`, `weather`), the sun and moon discs and stars (`celestial`), surface lighting and shadows (`lighting-gi`), or exposure and tone mapping (`camera-optics`).

## What reality looks like

| Quantity | Value | Source |
|---|---|---|
| Rayleigh scattering at sea level (680, 550, 440 nm) | 5.802, 13.558, 33.1 x 10^-6 /m; scale height 8 km | Bruneton 2017 reference implementation; Hillaire 2020 (same constants) |
| Aerosol (Mie) extinction at the ground, reference papers | 4.44 x 10^-6 /m (scattering 3.996 x 10^-6, single-scattering albedo 0.9); scale height 1.2 km; phase asymmetry g = 0.8. Vertical AOD only 0.0053: 10 to 20 times below any natural continental background, so it is not used for the Natural Present | Bruneton 2017; Hillaire 2020 |
| Aerosol, Natural Present (pinned by atmosphere-0002) | OPAC "continental clean": AOD 0.082 at 550 nm (mixing layer 0.064 over 2 km, free troposphere 0.013, stratosphere 0.005), single-scattering albedo 0.97 (OPAC's column value; the engine uses libRadtran's OPAC optical properties at the ground, 0.938, 0.944, 0.951 at 630, 550, 445 nm, checked in atmosphere-0008), Angstrom exponent 1.1 to 1.4. Fitted to the engine's exponential: extinction at the ground 2.89 x 10^-5 /m at 550 nm, scale height 2.84 km above the local ground, HG g = 0.685. Phase function: the OPAC mixture itself, tabulated (atmosphere-0004); a single HG lobe with the same g is 11x too low at 0 deg, 2.5x at 2 deg, 2.3x at 180 deg | Hess, Koepke and Schult 1998, BAMS 79, 831-844, Table 3; fit by `tools/reference/derive_params.py`; phase table by `tools/reference/opac_phase.py` from libRadtran's OPAC Mie tables |
| Ozone absorption (680, 550, 440 nm) | 0.650, 1.881, 0.085 x 10^-6 /m at peak; tent profile from 10 to 40 km, peak at 25 km | Bruneton 2017; Hillaire 2020 |
| Top of the modelled atmosphere | 100 km above the surface (Hillaire) or 60 km (Bruneton) | same |
| Rayleigh vertical optical depth at 550 nm | about 0.097 at sea level; about 0.083 at the valley floor (1,300 m, pressure 86.7 kPa, ratio 0.855) | Bodhaine et al. 1999, J. Atmos. Oceanic Technol. 16; US Standard Atmosphere 1976 |
| Solar irradiance at the top of the atmosphere | 1,360.8 +/- 0.5 W/m^2 | Kopp and Lean 2011, GRL 38 |
| Sun angular diameter | about 0.53 deg | standard (owned by `celestial`) |
| Maximum visual range, pure Rayleigh air | about 290 km at sea level, 340 km at 1,300 m (Koschmieder: 3.912 / extinction at 550 nm) | arithmetic from the constants above |
| Visual range, Natural Present aerosol | about 100 km at the valley floor (total extinction 3.9 x 10^-5 /m at 550 nm: Rayleigh 1.0, aerosol 2.9). With the reference papers' aerosol it would be about 245 km; this spec's first draft used that figure | Koschmieder 3.912 / extinction. Hazier than the western-US natural visual range of roughly 150 to 250 km (IMPROVE; UNVERIFIED): see open question 1 |
| Haze over distance, horizontal at 1,300 m, 550 nm | transmittance 0.46 at 20 km (valley floor to the Wasatch crest), 0.14 at 50 km (across the Great Salt Lake), 0.96 at 1 km, 0.996 at 100 m | Beer-Lambert, ground extinction above, constant height |
| Limb from orbit | tangent path through one scale height is about 565 km long (sqrt(2 pi R H), R = 6,371 km, H = 8 km), which is why the atmosphere shows as a thin bright band | Chapman grazing-incidence geometry |
| Twilight | civil to sun -6 deg, nautical -12 deg, astronomical -18 deg; Earth's shadow and the Belt of Venus visible opposite the sun at civil twilight | standard definitions |
| Natural aerosol, not today's | Today's Salt Lake winter inversions are partly anthropogenic PM2.5. The Natural Present baseline (ADR 0004) has dust from playas, lake salt, and wildfire smoke, but no urban pollution. Pinned: AOD 0.082 at 550 nm (OPAC continental clean, row above), measured from the local ground | ADR 0004; atmosphere-0002 |

Geometric fact that matters for the implementation: Earth's geocentric radius is 6,378.1 km at the equator and 6,356.8 km at the poles (WGS84), and about 6,369 km at Salt Lake's latitude. The reference papers use a sphere of 6,360 km. A fixed sphere would put the valley floor at the wrong altitude by up to 20 km and misplace the limb. See Representation.

## Representation per scale band

The method is Hillaire 2020 (LUT-based, ground to space, multiple-scattering LUT), with Bruneton 2017 as the reference path. Both are proven (research 02 section 6).

| Band | What the atmosphere does here | Representation | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Planet limb, blue shell, terminator reddening; whole-disc aerial perspective on the ground | Per-pixel ray march through the transmittance and multiple-scattering LUTs (the camera is outside or high in the atmosphere, so the sky-view LUT and froxels do not apply) | When the camera drops below the atmosphere top (100 km) the sky switches to the sky-view LUT; both paths evaluate the same integral, so the switch is checked as a metric (`atmosphere.lut_switch_delta`) |
| B1 (200 to 10 km) | Aerial perspective dominates the look of terrain: valleys fade blue, distant ranges flatten | Sky-view LUT (192 x 108) for sky pixels; aerial-perspective froxel volume (32 x 32 x 32, slices to 128 km) for geometry; per-pixel ray march beyond 128 km | none: froxel and ray-march agree at the 128 km seam by construction (same integral); checked by `atmosphere.ap_transmittance_err` |
| B2 (10 to 1 km) | The Wasatch at 20 km has about 54% extinction; haze carries depth | same | none |
| B3 (1 km to 100 m) | Faint haze (4% extinction at 1 km) | same; froxel volume covers it | none |
| B4 (100 m to 1 m) | Aerial perspective under 0.4%: invisible. The atmosphere is now only a light source | Sun radiance at a point (transmittance LUT) and sky irradiance (9-coefficient spherical harmonics of the sky-view LUT, updated each frame) for `lighting-gi` | none: aerial perspective goes to zero physically, nothing is switched off |
| B5 (1 m to 1 mm) | Light source only | same SH and sun radiance | none |
| B6 (1 mm to 10 um) | Light source only (illumination under the "microscope" is still sun plus sky unless `camera-optics` adds transmitted light) | same | terminal |

**Planet shape.** The LUTs assume a sphere. Each frame the atmosphere uses a sphere whose radius is the WGS84 geocentric radius at the camera's nadir and whose centre lies on the ellipsoid normal through the nadir, so altitudes near the camera are exact. For B0 views of the whole disc the residual error at the far limb is up to the polar-equatorial difference (21 km); its visible effect is measured by `atmosphere.limb_profile_err` and is an open question.

## Inputs

- `celestial`: sun direction in ECEF (unit f64, converted to camera-relative f32), solar irradiance at the top of the atmosphere per RGB channel (from the solar spectrum integrated against the RGB convention below), later the moon.
- `core-coords` / `flight-camera`: camera position (f64 ECEF) and height above the ellipsoid.
- `planet-shape`: geocentric radius and ellipsoid normal at a latitude.
- `render-core`: `vis.depth` (reversed-Z), `color.hdr`, `frame.uniforms` (including `pre_exposure`).
- `terrain`, `ocean`, `water-lakes` (optional): mean diffuse ground albedo of the region under the camera, per frame, as `SkyFrameInput::ground_albedo` (ADR 0016, Proposed; water 0.06, land cover from terrain). Default 0.3 (`DEFAULT_GROUND_ALBEDO`) until a supplier exists. Changing it rebuilds nothing.
- `weather` (later): aerosol optical depth field; constant `AtmosphereParams` until then.

## Outputs (contract)

**Units and colour convention.** Radiance in W m^-2 sr^-1 per channel of linear Rec.709/sRGB primaries, obtained by integrating spectral radiance against the CIE 1931 2 deg colour matching functions and converting XYZ to linear Rec.709. The real-time model evaluates three representative wavelengths, 630, 550 and 445 nm (Hillaire and Bruneton use 680, 550, 440; 630 and 445 are where monochromatic direct transmittance equals the CIE-weighted Rec.709 channel transmittance, measured in atmosphere-0003). The error this causes is measured against the spectral reference, not assumed away. Values written to `color.hdr` are multiplied by `pre_exposure`.

CPU side:

```rust
pub struct AtmosphereParams {       // versioned; a change is a world change (determinism hash)
    pub version: u32,
    pub bottom_radius_m: f32,       // sphere fitted under the camera (Planet shape)
    pub ground_altitude_m: f32,     // altitude of that ground above sea level
    pub top_altitude_m: f32,        // 100_000 above sea level
    pub rayleigh_scattering: [f32; 3], pub rayleigh_scale_height_m: f32,
    pub mie_scattering: [f32; 3], pub mie_extinction: [f32; 3], pub mie_scale_height_m: f32, pub mie_g: f32, // above the local ground
    pub mie_phase_table: Option<&'static MiePhaseTable>, // tabulated aerosol phase (atmosphere-0004); None = Henyey-Greenstein(mie_g)
    pub ozone_absorption: [f32; 3], pub ozone_peak_m: f32, pub ozone_half_width_m: f32,
}   // ground albedo is per frame, SkyFrameInput::ground_albedo (ADR 0016; preset version 2)
pub fn sun_radiance_at(pos: WorldPos, sun_dir: DVec3, p: &AtmosphereParams) -> [f32; 3]; // CPU, for exposure and tests
pub fn transmittance(pos: WorldPos, dir: DVec3, p: &AtmosphereParams) -> [f32; 3];      // CPU, numerically integrated
```

GPU resources (registered with `render-core`, readable by any pass after `atmosphere.lut` and `atmosphere.sky`):

| Resource | Format | Parameterisation | Updated |
|---|---|---|---|
| `atmosphere.transmittance_lut` | 512 x 128 `Rgba32Float`, ln(optical depth) per channel in rgb (not transmittance: grazing rays reach T = 1e-9, below f16 and badly interpolated; experiments.jsonl); alpha: ln(aerosol density column, km), for the delta-M transmittance `transmittance_dm_from_lut` (atmosphere-0009). Not filterable: read with `transmittance_from_lut` (manual bilinear) | (height, cos view zenith), Bruneton/Hillaire mapping, written in heights above the ground to avoid f32 cancellation | when `AtmosphereParams` change |
| `atmosphere.multiscatter_lut` | 64 x 32 x 2 layers `Rgba16Float` (array). Layer 0: multiple scattering at ground albedo 0; layer 1: its derivative in albedo (exact: Hillaire's psi is linear in albedo). Readers use `layer0 + albedo * layer1` (ADR 0016). Delta-M truncated aerosol, real phase for the first scattering (atmosphere-0009) | (cos sun zenith with mu = t abs(t), t = 2u - 1, so texels crowd at the horizon; height), `ms_mu_from_unit` | when params change |
| `atmosphere.mie_phase_lut` | 256 x 1 `Rgba16Float`, rgb in 1/sr | aerosol phase at scattering angle pi (i / 255)^2 (a quarter of the texels inside 9 deg, for the diffraction peak) | uploaded when params change |
| `atmosphere.sky_view_lut` | 192 x 108 x 2 layers `Rgba16Float` (array). Layer 0: Rayleigh single scattering, multiple scattering and sunlit ground; layer 1: aerosol single scattering without its phase function, applied per pixel from `atmosphere.mie_phase_lut` (exact: sunlight's scattering angle is constant along a view ray). Both times solar irradiance and `pre_exposure` (keeps twilight out of f16 subnormals) | (relative azimuth from the sun 0 to 180 deg with cos az = 1 - 2u^2; view zenith non-linear, horizon at v = 0.5), Hillaire 2020 | every frame |
| `atmosphere.ap_volume` | 32 x 32 x 32 `Rgba16Float` | froxels over the view frustum, slices to 128 km; rgb = in-scattered radiance, a = mean transmittance | every frame |
| `atmosphere.sky_sh9` | storage buffer, 9 x `vec3<f32>` | sky irradiance as SH9 at the camera | every frame |

Shader module `atmosphere` (Slang) exports: `transmittance_to_top(height, cos_zenith)`, `sun_radiance(pos_rel_camera)`, `sky_irradiance(normal)`, `apply_aerial_perspective(radiance, pixel, depth)`, `sky_radiance(view_dir)`. Clouds and water call these instead of re-implementing scattering.

Passes: `atmosphere.lut` (transmittance and multiple scattering, skipped when params are unchanged), `atmosphere.sky` (sky-view LUT, froxel volume, SH9), `atmosphere.composite` (sky pixels plus aerial perspective applied to `color.hdr` where depth is valid, full screen, one dispatch).

Implemented so far (atmosphere-0004, `src/sky_pass.rs`, `shaders/sky.slang`): `atmosphere.sky` writes the sky-view LUT only (one 24 x 14 dispatch; froxels are atmosphere-0005, SH9 is atmosphere-0007). `atmosphere.composite` is a raster pass, one full-screen triangle with `color.hdr` loaded as its attachment, writing sky pixels (reversed-Z depth 0 in `vis.depth`) and discarding geometry pixels until aerial perspective lands (0005, which can blend `in-scatter + dst * transmittance` in the same pass). `sky_radiance(dir)` lives in `shaders/sky.slang` (it needs the sky-view LUT and the per-frame `SkyFrame` uniform). render-core's `frame.uniforms` does not yet carry `pre_exposure` or an inverse projection in code, so the atmosphere keeps its own per-frame uniform (`SkyFrameInput`: view-projection, up, camera height, sun direction, solar irradiance from `celestial::solar::sun_disc`, `pre_exposure`, and since ADR 0016 the regional `ground_albedo`); switch when render-core adds them.

## Budgets

- GPU time: **0.5 ms** at the worst point of The Dive (ARCHITECTURE.md section 6 line "Atmosphere + aerial perspective"). Layer target 0.4 ms, leaving 0.1 ms margin. Basis: Hillaire's slides report about 0.31 ms total on a GTX 1080 (research 02 section 6, attribution slightly ambiguous). The 4070 SUPER has several times the 1080's shader throughput (8.9 vs 35.5 nominal FP32 TFLOPS; Ada's figure counts dual issue, so the real gain is smaller), so 0.4 ms at 1080p leaves room. Expected worst point: B0 orbit views, where every planet pixel ray-marches.
- Split (provisional): `atmosphere.lut` 0 ms on normal frames (about 0.05 ms when params change; measured 0.085 ms since atmosphere-0009, slice to revisit), `atmosphere.sky` 0.1 ms, `atmosphere.composite` 0.25 ms at 1080p.
- VRAM: under 2 MB (all LUTs above sum to about 1.6 MB: transmittance 1 MB, sky view 332 KB with its two layers, froxels 262 KB, multiple scattering 32 KB with its two layers, the rest under 10 KB).
- Disk: 0 (LUTs are generated). Reference tables for the bench (libRadtran output) live in `bench/refs/public/atmosphere/`, under 10 MB.

## Metrics

The physics test against a reference is the primary metric. The reference is **libRadtran** (uvspec), run once offline by the bench and committed as tables; **MYSTIC** (libRadtran's Monte Carlo solver, fully spherical geometry) is used for limb and low-sun cases, because DISORT's pseudo-spherical correction treats only the direct beam and is unreliable for near-horizon views and twilight. Bruneton 2017 run spectrally (more than 3 wavelengths) is the cheaper cross-check and measures the RGB-vs-spectral error by itself.

Reference setup for the sky-dome scene: observer at 1,300 m on the Salt Lake Valley floor (40.70 N, 111.96 W), atmosphere profile `afglms` (mid-latitude summer), aerosol: OPAC continental clean (libRadtran's OPAC optical properties and profile, placed above the local ground, scaled to AOD 0.082 at 550 nm; chosen over the "rural" Shettle profile because OPAC publishes the natural-background AOD it is scaled to), ground albedo 0.3 Lambertian, Kurucz solar spectrum averaged to 5 nm, wavelengths 380 to 780 nm in 5 nm steps, converted to Rec.709 radiance as in the contract. Sun elevations: -4, 2, 5, 15, 30, 60 deg. View grid: zenith 0 to 90 deg in 5 deg steps, relative azimuth 0 to 180 deg in 15 deg steps.

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `atmosphere.sky_radiance_rmse` (physics): relative RMSE of luminance over the view grid, plus mean chromaticity error Delta u'v' | `bench/scenes/atmosphere/sky-dome-slc`, sun elevations >= 5 deg, vs libRadtran DISORT 16 streams | luminance <= 10%, Delta u'v' <= 0.01 (provisional: tightened to 2x measured noise after the first run) | **5.88%, 0.0075** through the shipping path on the RTX 4070 SUPER (sky-view LUT + `sky_radiance`; 7.7, 5.8, 5.2, 4.3% at sun 5, 15, 30, 60 deg), gated by test `sky_radiance_rmse_gate`. Was 8.50%, 0.0080 before atmosphere-0009 (delta-M and real-phase MS), 10.5% with one HG lobe. Of the u'v', 0.0042 is RGB alone (open question 2). Horizon band (view zenith 75 to 89.5 deg) vs the MYSTIC horizon rows: 6.9% at sun 5 deg, 7.4% at 15 (was 16.4%, 13.5%; DISORT itself is 2 to 3% bright there) |
| `atmosphere.twilight_radiance_rmse` (physics) | same scene, sun -4 and 2 deg, vs MYSTIC | luminance <= 25% (provisional) | **19.5%** through the shipping path (sun -4 deg: 25.9%, +2 deg: 9.3%; atmosphere-0009). Was 36.8%: the MS LUT's 32 linear texels in cos sun zenith made -4 deg 35% too bright by interpolation alone. Remaining: the glow towards the sun at -4 deg is 2 to 4x too dark (the stratospheric and free-tropospheric aerosol the 2.84 km exponential lacks: with libRadtran's profiles twilight is 10.3%, CPU) and the anti-sun horizon 0.56x. RGB alone is 1.3%. MYSTIC noise 1.5% (-4) and 0.5% (+2) per case in luminance |
| `atmosphere.transmittance_err` (physics, numerics) | 1,000 random (height, direction) pairs: LUT vs CPU numerical integration with 10,000 steps | max relative error <= 0.5% | 0.41% max, 0.055% p99 (`natural_present_slc`); 0.17% max (Hillaire constants). RTX 4070 SUPER |
| `atmosphere.ground_irradiance_err` (physics): direct plus diffuse horizontal irradiance | `sky-dome-slc`, sun 15, 30, 60 deg, vs libRadtran `edir + edn` | <= 5% | **0.44%** max (15 deg: +0.35%, 30: +0.44%, 60: +0.43%), CPU path (atmosphere-0009; was 0.8%, 5.4% with HG). Diffuse -1.6% to +0.8% at 5 to 60 deg (was -7.6% to +3.4%). Direct beam within 2.1% per channel at 15 deg and above. The shipping irradiance (SH9) is atmosphere-0007 |
| `atmosphere.limb_profile_err` (physics): radiance along a vertical cut through the limb | `bench/scenes/atmosphere/limb-400km` (camera at 400 km over 40.7 N), vs MYSTIC spherical | <= 20% RMSE (provisional) | 5.7% for tangent heights 0 to 32 km with the OPAC phase table (5.3% with HG; CPU ray march, atmosphere-0004); engine 2.1 to 2.6x too bright from 36 to 88 km (single-exponential Rayleigh, see Log; task 0006). MYSTIC noise 7.7% per case |
| `atmosphere.lut_switch_delta`: radiance jump when the camera crosses 100 km | `dive-orbit-to-valley` around the crossing frame | <= 1% mean, no visible step (temporal FLIP <= noise) | not measured |
| `pass.atmosphere` GPU ms p99 (sum of the three passes) | `dive-orbit-to-valley`, `stress-1000mph-100m` | <= 0.5 ms | **0.056 ms p99 on normal frames** (`atmosphere.sky` 0.021 p50 / 0.022 p99, slice 0.1; `atmosphere.composite` 0.029 / 0.034 p99, slice 0.25), plus 0.085 ms p99 for `atmosphere.lut` on frames where params change (slice 0.05 ms: 70% over; twice the MS texels and the phase lookups of atmosphere-0008/0009), so 0.141 ms worst (atmosphere-0009, 2026-12-11; was 0.049 + 0.057). `sky-bench timing 3000` (1920x1080 all sky, 8 s untimed warm-up) and `atmo-bench timing 2000`: 1 ms busy pass ahead, per-pass timestamps, exclusive `tools/gpu-lock`. RTX 4070 SUPER at 2,730 MHz median, P0 throughout the timed frames, 98% utilization, load average 1.3 to 1.7, desktop state not checked. Aerial perspective (atmosphere-0005) not yet included. Earlier: a first run with 1 s warm-up stayed at 1,440 MHz and read 0.095 ms |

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

1. **Which aerosol?** Decided by atmosphere-0002: OPAC continental clean, AOD 0.082 at 550 nm (Hess et al. 1998, Table 3), no urban component (ADR 0004). Still open, for the owner: it gives a valley-floor visual range of about 100 km, hazier than the 150 to 250 km often quoted for natural western-US visibility (IMPROVE; UNVERIFIED). OPAC's mixing layer is a global average; the Great Basin in a dry season may be cleaner. If an IMPROVE natural-conditions estimate for the Wasatch Front is pinned, the AOD is one number in the reference driver and one line in `derive_params.py`; season and dust/smoke events belong to `weather`.
2. **RGB vs spectral (ARCHITECTURE.md open question 8).** The atmosphere is where RGB hurts most (Rayleigh goes as wavelength^-4; sunset colours depend on the spectrum). Measure first: Bruneton's spectral path vs its 3-wavelength path gives the error with no engine work. If twilight error dominates `atmosphere.twilight_radiance_rmse`, consider 4 to 6 wavelengths in the LUTs (cheap: they are tiny). **Measured (atmosphere-0004)** with Bruneton's method on the engine's own model (81 wavelengths fitted per wavelength, CIE-integrated exactly as the reference): three channels cost 0.56% in sky luminance and 0.0042 u'v' (about half of the 0.0081 total) for sun >= 5 deg, 1.3% and 0.0095 u'v' at twilight. The luminance and twilight errors are the model's, not RGB's. More wavelengths would buy chromaticity only; no current gate needs them.
3. **Ellipsoid vs sphere** for whole-disc views. The per-frame nadir sphere is exact near the camera and wrong by up to 21 km at the far limb. Is that visible? `atmosphere.limb_profile_err` will tell.
4. **Ozone and the blue hour.** Ozone's Chappuis band is what keeps the twilight zenith blue. It is in the model but only at three wavelengths; check in the twilight metric.
5. **Thresholds are provisional.** 10% luminance RMSE is a starting gate, not a goal: Hillaire reports close agreement with path tracing for Earth-like atmospheres, so the real error after the first measurement should be lower. Tighten to 2x measured noise once a baseline exists.
6. **Aerosol height reference.** Decided by atmosphere-0002: aerosol is measured from the local ground, Rayleigh and ozone from sea level. Reasons: boundary-layer aerosol follows the terrain, and libRadtran itself places aerosol profiles relative to the model surface, so the reference and the engine agree by construction. Implemented with `ground_altitude_m` in `AtmosphereParams` (one ground height per LUT build, the sphere under the camera), not a terrain texture; a per-pixel terrain-following aerosol for B0/B1 views across mountains is not yet needed and would need the terrain height field in the sky pass.
7. **Polarisation** is ignored. Real skies are strongly polarised 90 deg from the sun; only matters if `camera-optics` ever simulates a polariser or `water-lakes` reflections need it.

## Log

- 2026-12-10: spec written (claude-agent-specs-b). Physics test against libRadtran and MYSTIC defined; budget 0.5 ms (target 0.4). M0 to M1.
- 2026-12-10: atmosphere-0002 and 0003 (claude-agent-atmo). Crate `stw-atmosphere`: `AtmosphereParams`, CPU integrator (`transmittance`, Simpson, 10,000 steps), pass `atmosphere.lut` shaped to the render-core frame graph (2 dispatches, skipped while the params hash and resource generation are unchanged), CPU sky integrator used for validation only. Reference: libRadtran 2.0.6 run offline by `tools/reference/libradtran_ref.py` (524 cases, results cached per case in `$STW_DATA/refs/atmosphere/runs`, rerun bit-identical for DISORT and for seeded MYSTIC), tables in `bench/refs/public/atmosphere/` (1.3 MB). Engine parameters fitted to the same atmosphere by `derive_params.py`. Changes against this spec, all with numbers in `experiments.jsonl`:
  - Transmittance LUT is 512 x 128 `Rgba32Float` holding ln(optical depth), and the mapping is written in heights above the ground. 256 x 64 `Rgba16Float` holding T has a 100% max error (grazing rays near the top have T near 1e-9); f32 km radii lose 2% of rho^2 near the ground to cancellation.
  - Channels at 630/550/445 nm instead of 680/550/440. The direct-beam error of the red channel falls from 18% to 0.4% at sun 15 deg (and from 47% to 2.4% at 5 deg). Sky chromaticity error rises from 0.0057 to 0.0080 u'v'. Three wavelengths cannot match both the transmitted and the scattered light; this is open question 2, now measured.
  - Aerosol pinned (open questions 1 and 6), and the haze and visual-range rows corrected: the first draft used the papers' aerosol, AOD 0.0053.
  - Found, not fixed: (a) the single-exponential Rayleigh profile is 1.6x too dense at 30 km and 2.4x at 50 km against afglms, which makes the limb 2 to 2.5x too bright above 36 km. A tabulated 1D density profile would fix it (follow-up). (b) Henyey-Greenstein g = 0.685 misses the sharp OPAC aureole and the sky is 10 to 25% dark near the horizon: diffuse irradiance is 3 to 18% low. (c) Twilight at -4 deg is 35% too bright. Hillaire's isotropic multiple-scattering LUT is the suspect; not yet isolated.
  - Sky metrics come from a CPU ray march through the GPU LUTs (no sky-view pass yet), so they measure the model and the LUTs, not a shipping pass.
- 2026-12-11: atmosphere-0004 (claude-agent-sky3). Passes `atmosphere.sky` (sky-view LUT) and `atmosphere.composite` (sky pixels into `color.hdr`), shader function `sky_radiance(dir)`, bench scene `sky-dome-slc` (`bench/scenes/atmosphere/sky-dome-slc/scene.toml`, `sky-bench dome`), tests `tests/sky.rs` including the gate. Every attempt in `experiments.jsonl`. Changes against this spec:
  - **Aerosol phase function tabulated.** The 10.5% miss was mostly the single Henyey-Greenstein lobe: the OPAC mixture (built by `tools/reference/opac_phase.py` from libRadtran's OPAC Mie tables, column asymmetry matching `derive_params.py` to 0.001) is 11x HG at 0 deg, 2.5x at 2 deg, 0.8x at 90 deg, 2.3x at 180 deg. Two or three HG lobes still miss it by 12 to 19% rms. New field `AtmosphereParams::mie_phase_table`, new resource `atmosphere.mie_phase_lut`. Sky RMSE 10.5% to 8.5%; ground irradiance error 5.4% to 0.8%; limb 0 to 32 km 5.3% to 5.7%.
  - **Sky-view LUT has two layers**: the aerosol single scattering is stored without its phase and the phase is applied per pixel (exact, because sunlight's scattering angle is constant along a view ray), so the diffraction peak costs no LUT resolution. The LUT adds 0.1 to 0.35% rms (max 1.2%) to the 128-sample f64 ray march. Values carry `pre_exposure` so twilight stays in f16's normal range.
  - **RGB vs spectral answered** (open question 2): three channels cost 0.6% luminance and 0.004 u'v' in daylight. The remaining luminance error is the model's.
  - Not fixed, follow-up `tasks/atmosphere/0009-twilight-and-horizon-error.md`: twilight 36.8% (multiple scattering is half the -4 deg radiance and about 2x what MYSTIC implies; the glow towards the sun is 4x too dark), and the horizon band 10 to 20% dark at all sun elevations.
  - Exploration ran on llvmpipe (software Vulkan, the same SPIR-V) while the GPU lock queue was over an hour long. The full `sky-bench dome` on the RTX 4070 SUPER gives the same numbers (8.50%, 0.0080; twilight 36.8%); GPU and llvmpipe domes agree to 0.06% rms, 0.23% max.
- 2026-12-11: atmosphere-0008 and 0009 (claude-agent-sky4, branch `atmosphere/0008-0009-albedo-twilight`, ADR 0016 Proposed). Every attempt in `experiments.jsonl`.
  - **Ground albedo per frame.** Hillaire's psi = (L2_air + a G) / (1 - f_ms) is exactly linear in the albedo, so the MS LUT holds two layers (albedo 0 and d/dalbedo) and the sky pass applies `SkyFrameInput::ground_albedo`. `AtmosphereParams::ground_albedo` is gone (preset version 2). `ocean.toa_radiance_err` vs OSOAA at albedo 0.06: 32.4% -> 3.2% off glint, 21.3% -> 2.7% in glint.
  - **The twilight error was mostly interpolation.** 32 linear texels in cos sun zenith are 3.7 deg apart; psi falls by orders of magnitude between the horizon and -6 deg, and bilinear interpolation of that decay made the -4 deg sky 35% too bright. A 512 x 128 LUT converges to twilight 21.0%; a quadratic axis (mu = t abs(t)) gets there with 64 texels.
  - **Isotropic first scattering loses energy at low sun.** A brute-force second-order integral (`sky-bench second-order`, commit a442f28) gives 1.20 to 1.25x Hillaire's isotropic L2 at sun 2 to 5 deg (0.98 at 30 deg): forward-scattered sunlight stays in the dense low air. The MS LUT's first scattering now uses the real phase functions.
  - **The dark horizon band was real** (new MYSTIC rows: DISORT is only 2 to 3% bright there) and came from the aerosol forward peak counted as extinction for light that scatters again. Delta-M with the TMS correction (10 deg, f = 0.13 from the phase table) fixes most of it: band vs MYSTIC 16.4% -> 6.9% at sun 5 deg. The transmittance LUT's alpha now carries ln(aerosol column) for it.
  - Not shipped, measured: libRadtran's own profiles (tabulated per layer) bring twilight to 10.3%: the stratospheric and free-tropospheric aerosol (8x the exponential at 20 km) lights the -4 deg glow; the true Rayleigh profile alone makes twilight worse. Needs a layered density profile in the contract (with 0006). Ground reflection inside f_ms: rejected (sky 9.6%). A 3x3 colour matrix fitted on the spectral model: u'v' -0.003, a contract colour decision.
  - Aerosol single-scattering albedo in use: 0.938, 0.944, 0.951 (libRadtran's OPAC properties at the ground), not the 0.97 column value quoted above.
  - Timing (RTX 4070 SUPER, exclusive lock, P0 at 2,730 MHz): sky + composite 0.056 ms p99 (was 0.049), LUT recompute 0.085 ms p99 on param-change frames (was 0.057; slice 0.05 ms). Gallery 2026-12-11 `560`, `561`.
