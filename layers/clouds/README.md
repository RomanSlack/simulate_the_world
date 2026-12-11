# Layer: Clouds (`clouds`)

**Maturity:** M1 (Specced; crate `stw-clouds` has the snapshot decoder, CPU density, calibration and a parity-tested Slang density, not yet rendered)
**Bands:** content B0 to B3 (orbit to local); seen as sky from every camera band, so the layer draws at B4 to B6 too (from its B3 representation, see Representation)
**Depends on:** `atmosphere` (transmittance LUT, sun radiance, sky irradiance, aerial perspective), `celestial` (sun direction), `core-coords` (f64 ECEF, anchors, `SimTime`), `planet-shape` (ellipsoid, geodetic conversion), `procgen-core` (seeds and hashing), `render-core` (frame graph, `vis.depth`, `vis.motion`, `color.hdr`, `frame.uniforms`), `terrain` (height for cloud-terrain intersection, mean ground albedo), `data-pipeline` (weather snapshot tiles)
**Depended on by:** `lighting-gi` (cloud shadows on the ground, cloudy sky irradiance), `water-lakes` and `ocean` (cloudy sky in reflections), `camera-optics` (scene luminance in and around cloud), `weather` (later: may take over the weather snapshot, see Open questions), `bench` (physics and data tests)

## Purpose

Liquid and ice clouds as participating media: where they are, how dense they are, and how sunlight and skylight scatter through them, from the whole-disc view in orbit down to flying through a cumulus at hundreds of metres per second and looking up at it from Twin Peaks. It publishes cloud radiance and transmittance for the screen, a sun-transmittance query (cloud shadows) and a cloudy-sky radiance and irradiance for other layers. It is **not** responsible for clear-air scattering and aerial perspective (`atmosphere`, whose model clouds call instead of re-implementing), precipitation, radiation fog and valley inversions, wind fields and weather evolution (`weather`), the sun disc (`celestial`), surface lighting (`lighting-gi`), or exposure (`camera-optics`). Cloud volumes that intersect terrain (hill fog, a cap cloud on Twin Peaks) are clouds; fog that forms at the ground (inversion fog, "pogonip") is `weather`.

## Decision 1: where the clouds come from (and whether "climatology" fits the Natural Present)

The task brief suggested a global coverage field from a measured cloud **climatology** (MODIS, ISCCP). That is the wrong primary input, for three reasons:

1. **A climatology is an average, and an average does not look like any day.** The monthly mean cloud fraction is a smooth field around 0.5 to 0.7 almost everywhere over the oceans (global mean 67%, land 55%, ocean 72%: King et al. 2013). Rendered as clouds, it is a uniform grey veil. The orbital view in The Dive ("cloud systems over the Pacific") needs *weather*: frontal bands, comma-shaped cyclones, the ITCZ line, open and closed cell stratocumulus, clear deserts. Those structures exist in no mean field.
2. **The Natural Present is defined by 1991 to 2020 normals (ADR 0004), not by one mean state.** A real day drawn from 1991 to 2020 is by construction a sample of exactly that climate. A mean field is not a sample of anything.
3. **Climatology is still the right referee.** Over many weather days, our clouds must reproduce the climatology. That makes MODIS and ISCCP evaluation data (bench), not runtime inputs.

**Chosen: a reanalysis "weather snapshot" for the macro field (B0 to B1), procedural downscaling below its grid (B1 to B3), climatology for validation.**

| Option | Verdict |
|---|---|
| Monthly cloud climatology (MODIS MOD08_M3, ISCCP-H) as the coverage field | Rejected as input (reasons above). Kept as the validation target for statistics over many days |
| **Reanalysis snapshot: ERA5 (0.25 deg, hourly, cloud fraction and cloud liquid and ice water on 37 pressure levels)** | **Chosen.** Physically consistent cloud, humidity and wind from one assimilated atmospheric state; global; measured data in the sense of ADR 0003 (observations assimilated into a model, the same class as PRISM). Licence: CC BY 4.0 per ECMWF's ERA5 access conditions, so it fits the `open` profile. Fallback: NASA MERRA-2 (0.5 x 0.625 deg, 72 levels, `CLOUD`, `QL`, `QI`; US government work per data.gov entries, exact terms to be confirmed) |
| Satellite cloud retrievals of one day (MODIS cloud mask, optical depth, top height; GOES or Himawari) | Rejected as input: polar-orbit swaths have gaps and hours between them; geostationary disks miss the poles; both contain contrails and ship tracks (human-made clouds the Natural Present excludes); and pasting a retrieval onto the globe is close to "satellite imagery as texture", which principle 3 forbids. Used for evaluation |
| Stochastic weather generator conditioned on climatology | Rejected for now: synthesizing realistic cyclones and fronts is unsolved research; no structure we would trust from orbit. Possible later for "any day" variety |
| Run a cloud-resolving model ourselves | Not yet. The path to real weather evolution; belongs to `weather` |

Two Natural Present caveats, stated rather than hidden:
- **Human-made clouds are absent for free (checked in clouds-0004).** ERA5 runs IFS cycle 41r2. Its physics documentation (IFS CY41R2 Part IV, ECMWF 2016) has no aviation or contrail term: no aircraft water vapour or soot source exists, so persistent contrails cannot form as such. Natural ice-supersaturated regions are represented (Tompkins et al. 2007), so natural cirrus where contrails would persist is present, as it should be. Ship tracks cannot form either: the autoconversion (Khairoutdinov and Kogan 2000) uses a fixed droplet number concentration, 50 per cm^3 over sea and 300 per cm^3 over land, and the radiation r_eff (Martin et al. 1994) takes CCN from 10 m wind speed and land or sea only, so no ship-emitted aerosol reaches the clouds. Both features are also far below the 28 km grid. Satellite products would have included both.
- **Aerosol-cloud interaction is present-day.** Without industrial aerosol, continental clouds would have fewer condensation nuclei, larger droplets and slightly lower albedo (the Twomey effect; IPCC AR6 puts the global aerosol-cloud forcing at about -1.0 W/m^2, range -1.7 to -0.3). M2 uses present-day droplet sizes; see Open questions.

**The default weather day** is chosen by a deterministic script (clouds-0004), not by taste: a date in 1991 to 2020 within 15 days of the golden paths' calendar date (the stress path uses 21 June), whose Salt Lake area cloud fraction lies inside the climatological interquartile range for that date, with low or mid cloud over the Wasatch at the path hour (cumulus to fly through and to see from Twin Peaks), and global cloud fraction within one standard deviation of the monthly mean. Ranked by distance to the medians; ties broken by earliest date. The snapshot id is part of the world identity (determinism hash).

**Chosen (clouds-0004, `pipeline/clouds/select_day.py`): 2012-06-25, 18:00 UTC.** Of 930 candidates (1991 to 2020, 6 June to 6 July), 311 pass the Salt Lake IQR (0.036 to 0.523, median 0.184) and the global 1 sigma test (0.6294 +- 0.0115), 140 also have cloud over the Wasatch. 2012-06-25 scores 0.049: Salt Lake tcc 0.207, global 0.6291, Wasatch mid cloud 0.22, low 0. Runners-up: 2016-07-05 (0.079), 1992-06-09, 2017-07-03, 2017-06-06. Low cloud is 0 over the Wasatch on all five: ERA5's low layer there spans only the surface to 0.8 of surface pressure (about 1.8 km above the 1.6 km terrain), and summer cumulus bases near 5 km MSL fall in the mid layer, so "low or mid" is the right test. The inputs are recorded with sha256 per chunk; `verify_selection.py` re-fetched 9 chunks byte-identically.

## Decision 2: one density function, one ray marcher, LOD by band-limiting

The same density function `sigma_t(p, t)` is used in every band. Bands differ only in how many noise octaves are summed (an octave is included when its wavelength exceeds twice the pixel footprint, faded in smoothly, as `procgen-core`'s fbm morph weighting does) and in the ray-march step length. There is no separate 2D cloud layer for orbit that has to be matched to a 3D one: appearance consistency between bands is then a property of one function, tested by a metric, not a hope about two renderers. This follows the direction of Nubis Cubed (Schneider 2023: voxel cloud data plus detail added at render time) and UE's volumetric cloud (one marcher, ground to space).

Cost of this choice: B0 views march a thin shell for every planet pixel instead of reading a texture. At 10,000 km the footprint is about 10 km per pixel and the cloud shell is 10 to 15 km thick, so 4 to 8 steps suffice; the limb (rays up to about 780 km through a 12 km shell, 2 sqrt(2 R h)) is the expensive case. Spike S9 measures it; the fallback is a 2D optical-depth impostor at B0 calibrated to the 3D field (`clouds.lod_reflectance_delta` decides).

### The density function

```
column(p)            = weather snapshot columns at p's lat/lon, bilinear on the 0.25 deg grid:
                       per layer L in {low, mid, high}: cover f_L, base z0_L, top z1_L, in-cloud water path W_L, phase (liquid | ice)
coverage noise n(p)  = 3D fbm sampled on the sphere at p (ECEF), zero-mean, CDF F_n tabulated once
cloudy(p)            = n(p) > F_n^-1(1 - f_L)                 (coverage-preserving threshold, per layer)
shape(p)             = height profile of the cloud type in [z0_L, z1_L] (cumulus: rounded top, flat base; stratus: slab)
                       x erosion by a second 3D noise (Perlin-Worley, Schneider 2015), octaves limited by footprint
sigma_t(p)           = 3 LWC(p) / (2 rho_w r_eff)              (Stephens 1978), LWC from W_L spread over the cloudy volume
advection            = detail noise displaced by the snapshot's wind at the layer height times (t - t_snapshot)
```

- **Noise lives in ECEF 3D, not on the cube-sphere lattice.** A 3D field restricted to the sphere has no cube-face seams and no projection anisotropy (both open problems for 2D lattice noise, `procgen-core` open questions 7 and the 1.8x cell-size range). The tiling noise volumes are generated **on the CPU** from `procgen-core` seeds with integer hashing and IEEE basic ops, so their texels are bit-identical on every machine; only GPU texture filtering adds a continuous difference (within tolerance, rule 3). Sampling uses a per-octave offset `(camera_ecef - wind * t) mod period` reduced on the CPU in f64 and integer `SimTime` ticks, plus camera-relative f32 ray offsets, so precision does not degrade at Earth radius.
- **Discrete decisions** (cloud type per column, ice or liquid, any placed object such as an individual cumulus cell centre if a later version adds them) come only from integer hashes of `procgen-core` keys at a fixed placement level. Cloud density itself is a continuous field.

## What reality looks like

| Quantity | Value | Source |
|---|---|---|
| Global cloud fraction | about 67% (MODIS cloud mask); land about 55% with a strong seasonal cycle, ocean about 72% | King et al. 2013, IEEE TGRS 51(7) |
| Salt Lake City sunshine | about 66 to 68% of possible annually; 80 to 83% in June to August; about 40 to 45% in December and January (inversion stratus) | NOAA normals 1961 to 1990 as tabulated by Wikipedia "Climate of Salt Lake City"; WRCC Utah narrative (65 to 75% spring to fall, about 50% winter). Exact 1991 to 2020 values UNVERIFIED |
| Cloud classes (ISCCP) | optical depth thresholds 3.6 and 23; cloud-top pressure 680 and 440 hPa: cirrus is high and tau < 3.6, stratocumulus low and 3.6 to 23, deep convection high and tau > 23 | Rossow and Schiffer 1999, BAMS 80 |
| Droplet effective radius | near-global mean about 8.5 um over land, 11.8 um over ocean | Han, Rossow and Lacis 1994, J. Climate 7 |
| Liquid water content | stratocumulus about 0.1 to 0.5 g/m^3; cumulus up to about 1 g/m^3 near adiabatic | textbook range (Pruppacher and Klett 1997); exact figures UNVERIFIED |
| Extinction | sigma_t = 3 LWC / (2 rho_w r_eff). LWC 0.3 g/m^3 at r_eff 10 um gives 0.045 /m (mean free path 22 m). Range over the rows above: about 0.01 to 0.1 /m | Stephens 1978, J. Atmos. Sci. 35; arithmetic |
| Visibility inside cloud | 3.912 / sigma_t: about 40 to 400 m (fog is defined as visibility under 1 km) | Koschmieder; WMO definition of fog |
| Optical depth | 1 km thick cumulus at 0.045 /m: tau about 45; 300 m stratocumulus at 0.03 /m: tau about 9; cirrus: tau under 3.6 | arithmetic; ISCCP classes |
| Single-scattering albedo of water droplets (visible) | about 0.99999: absorption negligible, all darkening is geometry | Hansen and Travis 1974, Space Sci. Rev. 16 |
| Phase function | strongly forward-peaked Mie, asymmetry g about 0.85 for droplets, about 0.75 to 0.8 for ice crystals; features: forward peak (silver lining), cloudbow near 138 deg scattering angle, glory at 180 deg. An HG plus Draine blend matches the Mie function for droplet diameters 5 to 50 um | Hansen and Travis 1974; Jendersie and d'Eon 2023 (SIGGRAPH Talks); Kallweit et al. 2017 on what HG loses |
| Albedo of a thick conservative cloud | two-stream: R = (1 - g) tau / (2 + (1 - g) tau): 0.43 at tau 10, 0.77 at tau 45, 0.88 at tau 100 | two-stream approximation (Bohren 1987, Am. J. Phys. 55); slab test against libRadtran replaces this in the bench |
| Broken clouds are darker than their mean | heterogeneous stratocumulus reflects like a uniform cloud with about 0.7 of its mean optical depth (plane-parallel albedo bias) | Cahalan et al. 1994, J. Atmos. Sci. 51 (fractal stratocumulus) |
| Cloud size distribution | power law in horizontal size from about 0.1 km to over 1,000 km, exponent about -1.66 | Wood and Field 2011, J. Climate 24 |
| Summer cumulus base over the valley | lifting condensation level about 125 m per K of dewpoint depression; a June afternoon at 32 C with dewpoint 2 C gives about 3.75 km above the valley floor, about 5 km MSL, i.e. above the Wasatch crest (3.4 km at Twin Peaks) | Lawrence 2005, BAMS 86; temperatures are an illustrative estimate (UNVERIFIED), the snapshot provides real values |
| Tropopause at 40 N in summer | about 11 to 12 km; cumulonimbus anvils and cirrus near it | US Standard Atmosphere 1976 (tropopause 11 km); seasonal value UNVERIFIED |
| Clouds from orbit | 10,000 km away a pixel is about 10 km (1080 px over 60 deg); at 400 km about 390 m; a 1 km cumulus is resolved only below roughly 1,000 km distance. A 0.25 deg grid cell (28 km) spans about 3 px at 10,000 km and 72 px at 400 km, so procedural structure must take over below about 2,000 km | arithmetic |
| The Dive through the cloud layer | at k = 0.46 /s the camera crosses 4 km to 2 km above ground in about 1 to 1.5 s (v about 0.9 to 1.8 km/s, 9 to 18 m per frame). At the load cap R_max = 4.47 /s and 3 km, v = 13.4 km/s, 134 m per frame, more than the in-cloud visibility. On the stress path's 447 m/s, 4.5 m per frame | flight-camera spec; arithmetic |

## Representation per scale band

| Band (camera distance to surface) | What clouds are here | Representation | Source | Handoff to next band |
|---|---|---|---|---|
| B0 (10,000 to 200 km) | Weather systems on the disc; the limb; cloud tops lit past the terminator; long cloud shadows near the terminator | Density function with the macro field and 1 to 2 coverage octaves (wavelengths of tens of km); 4 to 8 march steps through the shell; light: sun transmittance from the column optical depth (no secondary march at footprints above 1 km) plus the multiple-scattering term | ERA5 snapshot (data), coverage noise (procedural) | Octaves fade in by footprint; no switch. Checked by `clouds.lod_reflectance_delta` (B0 vs B1 render of the same area) |
| B1 (200 to 10 km) | Individual cumulus, cells, cloud streets, shadows on terrain | Same function plus shape and first erosion octaves; 32 to 64 steps, empty-space skipping by the coarse field (Schneider 2015's cheap-then-full sampling); 6-sample sun march; terrain shadows from `clouds.shadow_map` | same | none: continuous octave fade |
| B2 (10 to 1 km) | The camera can be in the layer: towers beside it, bases above, fly-through | Same plus the finest erosion octaves near the camera; the near segment of each ray (see Fly-through) is marched every frame without temporal reuse | same | none |
| B3 (1 km to 100 m) | Clouds are above or around; cloud meeting terrain (cap cloud, hill fog) | Same function; rays stop at `vis.depth`; terrain inside cloud gets aerial-perspective-like extinction from the in-cloud segment | same, plus `terrain` height | Camera bands B4 to B6 reuse the B3 configuration unchanged |
| B4 to B6 (camera below 100 m) | Sky only: clouds seen from the ground or the grass | B3 configuration; the camera barely moves (v under 46 m/s and usually under 1 m/s), so temporal accumulation converges and the pass runs at its reduced budget | same | terminal |

## Lighting

- **Sun radiance at a sample** = `atmosphere::sun_radiance(pos)` (transmittance LUT x top-of-atmosphere irradiance) x cloud transmittance toward the sun. Cloud transmittance: 6 samples in a cone toward the sun, exponentially spaced (Schneider 2015 uses 6 cone samples), at B1 to B3; the column optical depth at B0.
- **Phase:** liquid: HG plus Draine blend with Jendersie and d'Eon's parameters for the snapshot's droplet size (gives the silver lining and a cloudbow); ice: HG g = 0.75 at M2.
- **Multiple scattering:** Wrenninge, Kulla and Lundqvist 2013 octaves (sigma_s x a^n, sigma_t x b^n, phase g x c^n, a <= b for energy conservation), as Frostbite (Hillaire 2016, N = 2 to 3) and UE do. Their published defaults are tuned by eye; **here (a, b, c) are fitted** to the slab reference (libRadtran) and the Mitsuba cumulus scenes (clouds-0008). Candidates to beat it later, each measured on the same metrics: a precomputed multiple-scattering transfer table in the spirit of Hillaire 2020's atmosphere MS LUT, Bouthors et al. 2008 (I3D), and radiance-predicting networks (Kallweit et al. 2017; MRPNN, Hu et al. 2023; real-time cost on our GPU UNVERIFIED).
- **Skylight:** `atmosphere::sky_irradiance(up)` attenuated by the optical depth above the sample within its layer, plus ground bounce from below: `terrain` mean albedo x sun irradiance x cloud shadow at the ground (lit cloud bases over salt flats and snow).
- **Integration:** energy-conserving analytic step integration (Hillaire 2016, section 5.6.3) with per-frame jittered step offsets from the frame index (no wall clock).
- **Aerial perspective:** cloud radiance is attenuated and in-scattered with `atmosphere::apply_aerial_perspective` at the transmittance-weighted mean cloud distance (`clouds.depth`), with the atmosphere's own per-pixel march beyond 128 km. Known approximation (also in UE): the scene behind a cloud receives full aerial perspective including the segment in front of the cloud. Measured in `clouds.flip_vs_pathtraced` views with distance, not assumed small.
- **Clouds into other layers' lighting:** `clouds.shadow_map` (terrain, water, vegetation, through `lighting-gi`) and `clouds.sky_view` / `clouds.sky_sh9` (skylight under overcast, reflections). Light shafts in the clear air (cloud shadows inside the atmosphere's froxel volume) need `atmosphere` to sample `clouds.shadow_map`: a later contract change requested from `atmosphere`, not part of M2.

## Fly-through at speed, and temporal reuse versus the hard budget

**Temporal reuse is allowed, and it does not threaten the p99 gate by itself.** Amortization keeps the per-frame cost constant (the same number of rays every frame); the p99 risk comes from variable-cost marching (dense views, grazing views), which is bounded separately with fixed step caps. What temporal reuse threatens is *quality* (ghosting, smearing, flicker), and that is measured (`clouds.temporal_err`).

**Determinism:** history makes frame N depend on frames before it. That is rendering state, like render-core's TAAU, not content: the density field is a pure function of (position, sim time, snapshot, seed), and its hash is what the determinism gate and the `dive-grass-to-orbit` reversal compare. History is reset at path start, so bench image hashes per (GPU, driver) stay reproducible.

**Scheme (M2):**
1. March at half resolution per axis (960 x 540, 0.52 M rays) every frame. Nubis 2015 updated 1 of 16 pixels per frame in a quarter-resolution buffer; at 100 FPS a 16-frame convergence is 160 ms, too slow for fly-through, so sparse updating is a fallback, not the default.
2. Temporal accumulation (exponential average, Hillaire 2016 section 5.5.3) reprojected with `clouds.depth`; history clamped to the current neighbourhood's colour box.
3. **Near segment without reuse.** A volume has no single depth; reprojection fails where the camera's motion per frame is not small against the distance. Each ray is split at `D_near = clamp(50 x |v| x dt, 0, 5 km)`, where per-frame motion is 2% of the distance. The near segment is marched every frame (up to 24 steps) and composited without history; the far segment is accumulated. At 447 m/s, D_near = 224 m; at the Dive's 0.9 to 1.8 km/s in the cloud layer, 0.45 to 0.9 km; at 13.4 km/s it clamps at 5 km; standing on Twin Peaks it is 0.
4. **Inside a cloud,** rays terminate early (transmittance below 1% after about 4.6 / sigma_t, 46 to 460 m), so the in-cloud frame is cheap per ray even though nothing is reused. The expensive frames are grazing views over a broken layer and the orbital limb, which are capped by a fixed maximum step count.

**What the camera does in cloud.** `flight-camera` keys speed on distance to *terrain*, so cloud-relative optical flow is not bounded by R_max: at the cap in a cloud at 3 km the camera moves 134 m per frame, beyond in-cloud visibility, and every frame is a new whiteout. That is physically honest (a fast aircraft in cloud sees featureless white) but untested for flicker. This spec does not change the camera contract; S9 measures flicker at the Dive rate and at the cap. If it fails, the proposal (ADR) is an optional cloud term in the camera's distance query.

## Inputs

- `atmosphere` (shader module and resources, per its contract): `sun_radiance(pos_rel_camera)`, `transmittance_to_top`, `sky_irradiance(normal)`, `apply_aerial_perspective`, `sky_radiance(view_dir)`, `atmosphere.transmittance_lut`, `atmosphere.ap_volume`, `atmosphere.sky_sh9`. The radiance units and Rec.709 convention of the atmosphere contract are used unchanged.
- `celestial`: sun direction (ECEF, unit), via the same uniform the atmosphere reads.
- `core-coords`: `WorldPos`, anchors, `SimTime` (integer ticks; exact phase reduction on the CPU).
- `planet-shape`: geodetic conversion (lat/lon for snapshot lookups), local up.
- `procgen-core`: `LayerSeed`, `seed4`, `pcg4d` for noise volume generation and discrete decisions.
- `render-core`: `vis.depth`, `vis.motion`, `color.hdr`, `frame.uniforms` (including jitter, frame index, `pre_exposure`).
- `terrain`: height at a point (cloud-terrain intersection; CPU and shader), mean ground albedo under the camera (constant 0.3 until provided, as in `atmosphere`).
- `data-pipeline`: weather snapshot tiles, format below, built by `pipeline/clouds/` (clouds-0004). `Snapshot::synthetic()` (fixed bands, a front and a Wasatch cumulus field) stands in for tests that must run without data.

Weather snapshot tile format (`stw.clouds.snapshot/1`, written by `pipeline/clouds/build_snapshot.py`, read by `stw_clouds::Snapshot`; the Python `read_snapshot` is the reference decoder): global 0.25 deg grid (1440 x 721, ERA5 node order, lat 90 to -90, lon 0 to 359.75; values are point values at the nodes, interpolated bilinearly), three layers (low, mid, high: split at 0.8 and 0.45 of surface pressure, ERA5's lcc / mcc / hcc convention).
- Header (90 bytes, little-endian, `<4sHHHHBBBBq32sffffQQH`): magic `STWC`, version 1, header length, nlon, nlat, nlayers, source (1 `era5`, 2 `merra2`, 3 `synthetic`), codec (1 zstd), reserved, valid time (Unix s), id (32 bytes, e.g. `era5-2012-06-25T18`), height offset -1000 m and step 4 m, water path log10 range -2 to 4, compressed and raw payload lengths, attribution length. Then the attribution string, then the zstd payload.
- Payload, planar per layer: `cover u8 (/255)`, `base u16`, `top u16` (metres above the WGS84 ellipsoid = -1000 + 4 q), `water_path u16` (in-cloud g/m^2, log-encoded, 0 = none), `ice_fraction u8 (/255)` (the spec's `phase`, as a fraction), `wind_u f16`, `wind_v f16` (m/s at the layer's mid height); then `land u8 (/255)` once per column. 37 B per column, 38.4 MB raw, about 20 MB zstd (the spec estimated 50 and 15: the land byte was added because `CloudParams` has separate land and ocean r_eff).
- Heights: ERA5 geopotential to geometric height (sphere R = 6,371,229 m), plus the EGM2008 undulation (ellipsoidal heights, the world frame). Base and top: lowest and highest pressure level with cloud fraction >= 0.01 inside the layer and above ground, extended half a level, clipped to the layer; the lowest cloudy layer's base uses ERA5 `cbh` where it falls inside. Water path: liquid plus ice integrated over the layer's levels (trapezoid in p), rescaled so the three layers sum to ERA5's `tclw + tciw`, divided by cover.

## Outputs (contract)

CPU side:

```rust
pub struct CloudParams {               // versioned; a change is a world change (determinism hash)
    pub version: u32,
    pub snapshot: SnapshotId,          // which weather day and hour
    pub r_eff_liquid_um: [f32; 2],     // land, ocean (defaults 8.5, 11.8: Han et al. 1994)
    pub ice_g: f32,                    // 0.75
    pub ms_octaves: [f32; 3],          // Wrenninge (a, b, c), fitted (clouds-0008)
    pub ms_octave_count: u32,          // 3
    pub noise_periods_m: [f32; 4],     // tiling periods of the noise volumes
}
pub struct CloudSample { pub sigma_t_per_m: f32, pub ice_fraction: f32 }
/// Reference density, f64 positions. Same function as the shader within the stated tolerance.
pub fn cloud_density(pos: WorldPos, t: SimTime, lod_footprint_m: f32, p: &CloudParams, s: &Snapshot) -> CloudSample;
/// Snapshot columns at a point (cover, base, top, water path per layer).
pub fn cloud_column(pos: WorldPos, s: &Snapshot) -> CloudColumn;
/// Sun transmittance through cloud at a point (CPU reference for shadows and exposure).
pub fn cloud_sun_transmittance(pos: WorldPos, sun_dir: DVec3, t: SimTime, p: &CloudParams, s: &Snapshot) -> f32;
```

GPU resources (readable after the named pass):

| Resource | Format | Meaning | Written by |
|---|---|---|---|
| `clouds.radiance` | `Rgba16Float`, render_resolution / 2 | rgb: cloud in-scattered radiance with aerial perspective applied, x `pre_exposure`; a: cloud transmittance | `clouds.reconstruct` |
| `clouds.depth` | `R32Float`, render_resolution / 2 | transmittance-weighted mean distance to cloud, metres; +inf where no cloud | `clouds.reconstruct` |
| `clouds.shadow_map` | 2 cascades, 1024 x 1024 `Rgba16Float` each, sun-space orthographic (20 km at about 20 m per texel, 200 km at about 200 m) | Hillaire/UE "beer shadow map": front depth, mean extinction, max optical depth | `clouds.shadow` |
| `clouds.sky_view` | 192 x 108 `Rgba16Float`, same parameterisation as `atmosphere.sky_view_lut` | sky radiance including clouds, seen from the camera | `clouds.sky` |
| `clouds.sky_sh9` | storage buffer, 9 x `vec3<f32>` | irradiance SH9 of `clouds.sky_view` (replaces `atmosphere.sky_sh9` for consumers that want clouds) | `clouds.sky` |

**As implemented in `stw-clouds` (clouds-0005), differences from the sketch above:**
- `CloudParams` gains `r_eff_ice_um` (provisional 30 um; ice optical depth needs its own radius) and `snapshot` is a `String` id until `SnapshotId` exists in `core-coords`.
- `cloud_density(pos: DVec3, dt_s: f64, footprint_m: f64, p, s, noise: &CloudNoise)`: time is seconds since the snapshot's valid time (f64) until `SimTime` lands, and the noise is an explicit argument (`CloudNoise::new(&layer_seed(world_seed))`, built once, 128^3 x 4 channels, about 6 s with the coverage tables).
- Coverage calibration (`calibrate.rs`) is part of the density function: per snapshot node and layer, `cover_lod0` (cover where no coverage octave is resolved) and two threshold offsets (state 1: 8 km octave only; states 2 to 4). They are a deterministic function of (snapshot, noise), solved once per snapshot; without them a 0.25 deg cell's generated cover misses the snapshot by MAE 0.06, max 0.25 (realized noise of about a dozen 8 km blobs per cell). The GPU window carries them (31 floats per node).
- Layer seed: layer id 19 (row order of LAYERS.md, provisional until `procgen-core` publishes a registry), noise version 1. Noise volume digest (texels, tables) `71704935e2f201db 3966dfa2297580d5`, fixed in `tests/fixtures/noise_digest.txt`.
- `cloud_sun_transmittance` and every GPU pass are not implemented yet (clouds-0006 onward).

Shader module `clouds` (Slang) exports `cloud_sun_transmittance(pos_rel_camera) -> f32` (shadow map cascades inside their range, column optical depth beyond, so cloud shadows exist from orbit too), `cloud_density(pos_rel_camera, footprint_m) -> CloudSample`, `cloud_column(dir_from_planet_centre) -> CloudColumn`.

Passes, in frame order: `clouds.shadow` (after generation, before `lighting`), `clouds.march` (after `vis.depth` is final), `clouds.reconstruct` (temporal accumulation, near-segment merge, bilateral upsample to render resolution), `clouds.composite` (after `atmosphere.composite`: `color = color x T_cloud + L_cloud`), `clouds.sky` (sky view and SH9, amortized over 4 frames).

Tolerances other layers may rely on: CPU vs GPU density max absolute difference at most 1% of the maximum extinction in the test set; discrete decisions bit-identical; `cloud_sun_transmittance` shadow map vs CPU reference within 0.02 absolute.

## Budgets

ARCHITECTURE.md section 6 gives clouds **1.5 ms** at "the worst point of The Dive". This spec keeps 1.5 ms but questions the single line: the worst point for clouds (camera in or near the cloud layer, B1 to B2, where geometry is terrain plus forest-as-material) is not the worst point for geometry (grass and trees at B3 to B4, and the 1000 mph stress path at 100 m). A per-band split frees time where the frame is tightest.

- **GPU time, proposed:** `pass.clouds` p99 **<= 1.5 ms** on frames with camera distance above 1 km (B0 to B2), **<= 0.6 ms** at 1 km and below (B3 to B6). The 0.9 ms difference is offered to the geometry and vegetation lines at low altitude. Needs a `bench/budgets.toml` change with per-band lines and the lead's agreement (cross-cutting, see Open questions).
- **Basis.** Frostbite clouds: 1.60 ms at 1080p on Xbox One (half resolution, 16 samples, N = 2 scattering octaves, worst case looking at the horizon with 3/5 of the screen covered; Hillaire 2016, table 4). Horizon Zero Dawn: about 2 ms on PS4 after temporal reprojection, from about 20 ms without it (Schneider 2015). The RTX 4070 SUPER has about 27x the Xbox One's nominal FP32 rate (35.5 vs 1.31 TFLOPS; Ada's figure counts dual issue, so the real factor is lower, perhaps 10 to 15x). A Frostbite-class sky would cost roughly 0.1 to 0.2 ms here. Our extra cost is what neither game needed: orbit and limb views, fly-through with a non-reused near segment, every-frame half-resolution marching instead of 1-in-16, a secondary sun march, and terrain shadows over 200 km.
- **Bottom-up estimate (to be measured by S9):** 0.52 M rays x (64 primary samples + 40% in cloud x 64 x 6 sun samples) is about 110 M density evaluations x 3 texture fetches, about 340 M trilinear fetches; at roughly half the 554 GT/s bilinear rate (224 TMUs x 2.475 GHz) that is about 1.2 ms before empty-space skipping and early termination. So 1.5 ms is tight, not generous: S9 decides.
- **Split (provisional, B0 to B2 worst case):** `clouds.shadow` 0.10, `clouds.march` 1.00, `clouds.reconstruct` 0.20, `clouds.composite` 0.10, `clouds.sky` 0.05, margin 0.05. At B3 and below: march 0.35 (sky only, converged history, fewer steps), others unchanged.
- **VRAM:** about 85 MB, budget 96 MB. Noise volumes: 128^3 RGBA8 (8.4 MB) and 32^3 RGBA8 (0.1 MB); two snapshots 100 MB uncompressed would exceed this, so snapshots are stored on the GPU as BC-compressed or u8-quantized textures (about 25 MB for two); half-resolution radiance, history x 2 and depth x 2 (about 16.5 MB); shadow cascades 16.8 MB; sky view and SH negligible; transient march buffers from render-core's pool.
- **Disk:** one weather snapshot about 50 MB raw, about 15 MB zstd (measured: 38.4 MB raw, 20.2 to 20.4 MB zstd); the default day at hourly resolution about 0.4 GB (measured 0.49 GB); layer budget 1 GB. Validation data (MODIS daily L3 for the default day, ISCCP monthly) lives under `bench/refs`, under 200 MB. The full 1991 to 2020 hourly archive (about 260,000 snapshots, about 4 TB) is never stored; days are fetched by the pipeline on demand.

## Metrics

The reference stack: **libRadtran** (DISORT, already used by `atmosphere`) for plane-parallel slab clouds with its Mie tables for water clouds, which tests the multiple-scattering approximation against exact radiative transfer with no renderer in between; **Mitsuba 3** (`volpath`, heterogeneous grid volume exported from our CPU `cloud_density`, tabulated Mie phase via `tabphase`, sun and sky from the atmosphere layer's radiances) for 3D lighting with identical geometry (ARCHITECTURE.md section 6b); **ERA5** and **MODIS** for data accuracy. Mitsuba and libRadtran run offline only and are never linked.

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `clouds.slab_reflectance_err` (physics): relative error of nadir and 60 deg reflectance and transmittance of a horizontally infinite homogeneous slab, tau in {1, 4, 16, 64}, sun zenith 0 and 60 deg, liquid r_eff 10 um, 3 wavelengths | `bench/scenes/clouds/slab` vs libRadtran DISORT 32 streams | <= 10% for every case (provisional; tightened to 2x measured noise after the first run) | not measured |
| `clouds.flip_vs_pathtraced` (lighting): mean FLIP per view, plus relative luminance RMSE over cloud pixels | `bench/scenes/clouds/cumulus-box` (8 x 8 x 4 km procedural cumulus field, 25 m voxels), 4 views: sun behind, side sun, backlit (silver lining), from below; vs Mitsuba 3 at 4,096 spp | FLIP <= 0.10, luminance RMSE <= 15% (provisional) | not measured |
| `clouds.cover_vs_source` (data accuracy, consistency with the input): area-weighted cloud fraction of the generated field, evaluated on the CPU at 1 km and aggregated to the 0.25 deg grid, vs the snapshot's low, mid, high cover | default snapshot, all cells | mean absolute error <= 0.03, max <= 0.10 | era5-2012-06-25T18, all 1,038,240 cells after calibration: MAE 0.0014 / 0.0011 / 0.0010 (low / mid / high); max 0.27 / 0.25 / 0.28 (**fails**: all 570 cell-layers above 0.10 lie poleward of 70 deg, 471 of them poleward of 85 deg, where cells are 0 to 2.4 km wide; none equatorward of 70 deg). Uncalibrated: MAE 0.037 / 0.028 / 0.022, max 0.61 |
| `clouds.cover_vs_modis` (observation, report-only until a baseline exists): 1 deg cloud fraction vs MODIS MOD08_D3 / MYD08_D3 at matching local overpass times. **Measured against ISCCP-H HGG instead** (MODIS downloads need an Earthdata login), at matching 3-hourly UTC times | default day | target = ERA5's own score vs ISCCP-H: bias -0.002, r 0.64 (8 snapshots), r 0.76 for the daily mean (clouds-0004) | baseline only (ERA5 itself); generated field not measured |
| `clouds.size_distribution_slope` (statistics): power-law exponent of cloud horizontal sizes in the generated field between 1 and 100 km | default snapshot over the Pacific and the Great Basin | -1.66 +/- 0.2 (Wood and Field 2011) | -2.31 NE Pacific Sc (low), -2.32 Great Basin (mid), -1.81 tropical W Pacific (high); too steep: too many small clouds from the 1 to 2 km octaves (report only) |
| `clouds.lod_reflectance_delta` (consistency contract): mean reflectance per 5 km block of a 50 x 50 km area rendered at the B0 configuration from 300 km vs the B2 configuration from 20 km, downsampled to the same footprint | `bench/scenes/clouds/lod-pair` | <= 3% mean, <= 8% p95 | not measured |
| `clouds.temporal_err` (temporal quality): FLIP between the accumulated frame and a converged non-temporal render of the same frame (64x samples, no history); p95 over frames | `clouds-flythrough` path (proposed for `bench`: 30 km to 500 m above ground through a cumulus field over the Wasatch at k = 0.46 /s, then 3 s level in cloud at 447 m/s, then 1 s at R_max) | p95 <= 0.08 (provisional) | not measured |
| `pass.clouds` GPU ms p99 (sum of the five passes) | `dive-orbit-to-valley`, `clouds-flythrough` (camera above 1 km) / `stress-1000mph-100m`, `twin-peaks-walk` (1 km and below) | <= 1.5 / <= 0.6 | not measured |
| `clouds.ground_irradiance_err` (physics, for `lighting-gi`): mean direct plus diffuse irradiance on the ground under the field | `cumulus-box`, sun 30 and 60 deg, vs Mitsuba | <= 10% | not measured |
| `clouds.determinism` (hygiene): hash of the density at 10^6 fixed points quantized to 1e-4 /m on the CPU; CPU vs GPU max difference; discrete decisions bit-identical | `procgen-golden`-style fixed set | hash stable across thread counts; GPU within the contract tolerance | hash 351c4875c3b2d1ad on 1, 4 and 16 threads; noise bytes identical; Slang f32 vs f64 CPU on the RTX 4070 SUPER, 800,000 points (synthetic calibrated and ERA5 T18, 0 to 20 km footprints): max 0.36% of max extinction (tolerance 1%); llvmpipe reaches 1.9% at 4 fine-footprint points |

Realism (from M3, after the human validation study research 04 requires): `sky.patch_kid_far` on photo-matched views of Wasatch cumulus from the valley floor, and judged orbit views against public-domain astronaut photographs (evaluation only, `bench/references/`).

## Reference material for evaluation

- Schneider and Vos, "The Real-time Volumetric Cloudscapes of Horizon Zero Dawn", SIGGRAPH 2015 Advances: https://www.advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf (128^3 Perlin-Worley and 32^3 Worley volumes, 128^2 curl noise, 64 to 128 samples, 6 cone light samples, 20 ms naive to about 2 ms with 1-in-16 reprojection, on PS4).
- Schneider, "Nubis: Authoring Real-Time Volumetric Cloudscapes with the Decima Engine", SIGGRAPH 2017 Advances: https://advances.realtimerendering.com/s2017/ ; "Nubis, Evolved", SIGGRAPH 2022: https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf ; "Nubis Cubed" (voxel clouds for fly-through, Burning Shores), SIGGRAPH 2023: https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20(Advances%202023).pdf . Timings for 2022 and 2023 were not found in the text versions; not cited as numbers.
- Hillaire, "Physically Based Sky, Atmosphere and Cloud Rendering in Frostbite", SIGGRAPH 2016 PBS course: https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016-pbs-frostbite-sky-clouds-new.pdf (energy-conserving integration, Wrenninge octaves, 2D cloud shadow texture, table 4 timings).
- Unreal Engine Volumetric Cloud documentation (beer shadow maps, ground-to-space marcher): https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine
- Bauer, "Creating the Atmospheric World of Red Dead Redemption 2: A Complete and Integrated Solution", SIGGRAPH 2019 Advances (cited by Disney's Raya atmosphere paper for its multiple-scattering approximation; slides not read for this spec).
- Toft, Bowles and Zimmermann, "Optimisations for Real-Time Volumetric Cloudscapes" (2016): https://arxiv.org/abs/1609.05344 (1/16 of the steps with jitter, analytic integration and TAA).
- Högfeldt, "Convincing Cloud Rendering", Chalmers MSc thesis 2016 (Frostbite): https://publications.lib.chalmers.se/records/fulltext/241770/241770.pdf . The brief's "Hoegerl" could not be found; this is the nearest match.
- Microsoft Flight Simulator: global clouds from Meteoblue model data in roughly 250 million columns (Meteoblue partnership pages: https://business.meteoblue.com/articles/microsoft-flight-simulator-partnership-meteoblue ). No primary technical talk on its cloud renderer was found; forum analyses are not cited as fact. The design lesson that holds: a weather model's state, translated into appearance parameters, drives volumetric clouds globally, which is Decision 1.
- Wrenninge, Kulla and Lundqvist, "Oz: The Great and Volumetric", SIGGRAPH 2013 Talks.
- Jendersie and d'Eon, "An Approximate Mie Scattering Function for Fog and Cloud Rendering", SIGGRAPH 2023 Talks: https://research.nvidia.com/labs/rtr/approximate-mie
- Kallweit et al., "Deep Scattering: Rendering Atmospheric Clouds with Radiance-Predicting Neural Networks", SIGGRAPH Asia 2017: https://arxiv.org/abs/1709.05418 ; Hu et al., "Deep Real-time Volumetric Rendering Using Multi-feature Fusion" (MRPNN), SIGGRAPH 2023: https://sites.cs.ucsb.edu/~lingqi/publications/paper_mrpnn.pdf
- Bouthors et al., "Interactive Multiple Anisotropic Scattering in Clouds", I3D 2008.
- Cahalan et al. 1994, "The albedo of fractal stratocumulus clouds", J. Atmos. Sci. 51. Wood and Field 2011, "The distribution of cloud horizontal sizes", J. Climate 24. Stephens 1978, J. Atmos. Sci. 35. Hansen and Travis 1974, Space Sci. Rev. 16. Han, Rossow and Lacis 1994, J. Climate 7. Rossow and Schiffer 1999, BAMS 80. King et al. 2013, IEEE TGRS 51(7): https://modis-atmosphere.gsfc.nasa.gov/sites/default/files/ModAtmo/King_et_al.2013.pdf . Lawrence 2005, BAMS 86.
- Data: ERA5 (Hersbach et al. 2020, QJRMS 146; CC BY 4.0 per https://apps.ecmwf.int/datasets/licences/era5 ; attribution "Generated using Copernicus Climate Change Service information"); MERRA-2 (GES DISC, M2T3NPCLD / M2T3NVCLD); MODIS MOD08/MYD08 (NASA open data); ISCCP-H (NOAA CDR).
- Mitsuba 3: https://www.mitsuba-renderer.org ; libRadtran: https://www.libradtran.org
- Evaluation photographs (never engine inputs): NASA astronaut photography of the Great Basin and Pacific cloud systems (public domain), calibrated sky photographs as for `atmosphere`.

## Open questions

1. **Per-band budget lines.** This spec proposes 1.5 ms above 1 km and 0.6 ms below. That changes `bench/budgets.toml` and ARCHITECTURE.md section 6 (one line becomes two): needs the lead's decision, possibly an ADR, before M2.
2. **Who owns the weather snapshot?** This layer defines `stw.clouds.snapshot/1` because `weather` is M0 and not in The Dive. When `weather` is specced, snapshot selection, wind and time evolution probably move there, with clouds reading cloud columns from its contract.
3. **Pre-industrial droplets.** Should the Natural Present use larger, cleaner-air droplet radii over land (Twomey effect reversed)? Small visual effect (lower albedo, softer edges); needs a source for pre-industrial r_eff before changing defaults.
4. **ERA5 at 0.25 deg under-resolves convection.** Afternoon cumulus over the Wasatch may appear only as a partial cloud fraction, and deep convection is parameterized. The procedural downscaling must turn "30% low cloud in this cell" into cumulus, not stratus; the type rule (from convective indicators in ERA5 such as convective precipitation and CAPE) is unspecified.
5. **Camera speed in cloud.** If S9's flicker measurement fails at R_max, should the camera's distance query include clouds (an ADR on `flight-camera`'s contract)?
6. **3D noise ownership.** The tiled 3D noise volumes are generated here using `procgen-core`'s hash. If another layer (`weather`, `particles`, B6 translucent cells) needs 3D noise, it should move into `procgen-core`.
7. **Light shafts.** Cloud shadows in the clear air need `atmosphere` to sample `clouds.shadow_map` in its froxel pass; a request to that layer, not yet made.
8. **RGB vs spectral.** Clouds are nearly grey scatterers, so RGB should cost little here, but the cloudbow and glory are spectral. Low priority; measure with libRadtran's spectral slab output.
9. **Time evolution.** M2 freezes the snapshot and advects only detail noise. Interpolating between hourly snapshots without cumulus visibly morphing is unsolved.
10. **Where calibration runs.** Matching each 0.25 deg cell's cover needs per-node threshold offsets solved against the noise (12 min for the globe on 12 CPU threads under load). Options: compute in the pipeline and ship the offsets with the tile (4 more f16 per layer per column, about +6 MB raw), or solve on the GPU at load in clouds-0006. Either way the offsets depend on the noise seed, so they are part of the world identity.
11. **Polar cells.** On the lat-lon grid, cells poleward of 85 deg are narrower than the finer noise octaves, and calibration does not converge there (max error 0.28). Fix candidates: calibrate on equal-area aggregates poleward of 70 deg, or accept a cell-max gate only equatorward of 70 deg (the poles are 6% of the globe's area).
12. **Vertical walls.** Coverage noise is 2D per column (S9's fix), so cloud sides are vertical, and base and top are bilinear tents between snapshot nodes (visible in `gallery/2026-12-10/350-clouds-wasatch-xsection.png`). Erosion noise softens edges only at 200 to 800 m scales; cumulus shape needs a 3D shape term in clouds-0006 or later.
13. **High cover without ice water.** In 7 to 9% of nodes ERA5 has high cloud cover but almost no ice water in the layer (`layer2_cover_without_water` in the tile manifest); the generated cloud there is optically very thin. Accepted as ERA5's own state for now.

## Log

- 2026-12-10: spec written (claude-agent-clouds). Decisions: ERA5 weather snapshot (CC BY 4.0) instead of a climatology as the macro input, climatology for validation; one band-limited density function and ray marcher for all bands with 3D ECEF noise; Wrenninge octaves fitted to libRadtran slabs and Mitsuba 3; half-resolution marching with temporal reuse plus a non-reused near segment for fly-through. Budget 1.5 ms above 1 km, 0.6 ms below (proposed split). Spike S9 and tasks 0002 to 0008 created. M0 to M1.
- 2026-12-10/11: clouds-0002 reference tables (claude-agent-cloudref), in `bench/refs/public/clouds/` (2.2 MB; README there lists inputs, checks and what clouds-0008 must match). libRadtran 2.0.6 DISORT 32 streams, slab 2 to 3 km, r_eff 8.5 / 10 / 11.8 um, tau 1, 4, 10, 16, 32, 64, 100, 128 (thick cases added for clouds-0008), sun zenith 0 / 30 / 60, 41 wavelengths 380 to 780 nm, view zenith 0 to 75 deg x 5 azimuths, plus the reference-atmosphere case with and without aerosol. `wc_properties` crashes uvspec 2.0.6, so the same MIEV0 moments go in through `wc_file moments`. Independent CPU Monte Carlo at tau 16, sun 0: flux 0.13%, 50 of 52 radiances within 1.5%, exact backscatter 2.1%. Mie phase at 0.1 deg from an independent BHMIE agrees with MIEV0 to a median 0.5%. Findings: (1) the Jendersie and d'Eon 2023 published fit misplaces 13 to 14% of scattered energy and overstates g by 0.013; a refit halves that. (2) DISORT's exact-forward transmitted radiance is wrong for tau 4 to 16 (negative or 40x low), so `clouds.slab_reflectance_err`'s "nadir transmittance at sun zenith 0" must use the 10 deg view instead (the README states the filtering rule). (3) Two-stream R is within 3% for an overhead sun at tau >= 10 but 23 to 57% off at sun 60 and thin cloud. (4) The clouds are grey to 2% over 440 to 680 nm for tau >= 10.
- 2026-12-11: clouds-0004 and clouds-0005 to review (claude-agent-clouds2). Weather from Google's anonymous ARCO-ERA5 Zarr (no CDS account needed or created; CC BY 4.0); default day 2012-06-25 18 UTC by the deterministic `pipeline/clouds/select_day.py`; 24 hourly tiles of about 20.3 MB, cover round trip MAE <= 0.0007. An epoch bug (ARCO time index 0 is 1900, not 1940) made the first selection and download 40 years wrong; caught by the ISCCP baseline and fixed with an assertion against the store's time axis. Crate `stw-clouds`: decoder, f64 `cloud_density`, per-snapshot coverage calibration (MAE 0.03 -> 0.001; polar cells still fail the 0.10 max), Slang port. ISCCP-H replaces MODIS for the baseline (Earthdata login). Maturity stays M1 until clouds render.
