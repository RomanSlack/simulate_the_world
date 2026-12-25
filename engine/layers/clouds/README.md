# Layer: Clouds (`clouds`)

**Maturity:** M1 (Specced; crate `stw-clouds` renders: `clouds.march`, `clouds.reconstruct`, `clouds.composite` run in render-core's frame graph after `atmosphere.composite`, measured on The Dive paths in `examples/clouds_bench.rs`. Not M2 yet: within budget on the L40S since clouds-0010's baked clipmap, still over on the RTX 4070 SUPER, see Metrics and Log 2026-12-11 clouds-0010)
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
| B0 (10,000 to 200 km) | Weather systems on the disc; the limb; cloud tops lit past the terminator; long cloud shadows near the terminator | Density function with the macro field and 1 to 2 coverage octaves (wavelengths of tens of km); 4 to 8 march steps through the shell; light: sun transmittance from the column optical depth (no secondary march at footprints above 1 km) plus the multiple-scattering term. **clouds-0021:** a coarse sample (footprint over 250 m, full at 1 km) is composited as its cloudy fraction p of in-cloud extinction (independent columns, maximum overlap within a run of 8 km, random between runs), not as a medium diluted to p x the in-cloud extinction; clouds get the slab multiple scattering of their column (delta-Eddington) at every footprint in the Dive profile | ERA5 snapshot (data), coverage noise (procedural) | Octaves fade in by footprint; no switch. Checked by `clouds.lod_reflectance_delta` (B0 vs B1 render of the same area) and the orbit scorecard's cross-scale terms (`tools/orbit/`) |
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
| `clouds.sun_transmittance` (ADR 0037; implemented, clouds-0016) | 1024 x 1024 `R16Float`, sun-space orthographic, texel-snapped, centred on the camera (above 4.5 km: on the point 4.5 km up below it), half-width 48 km (94 m per texel) up to 24 km of height, then doubling with it to 384 km, fading out from 200 to 400 km of height; placement in `CloudState::sun_map` (`shadow::SunMapping`) | exp(-tau) of direct sun through every cloud layer along the texel's sun line; 1 on the border (no cloud outside) | `clouds.shadow` |
| `CloudState::sky_ratio` (CPU, clouds-0016) | `[f32; 3]` | cloudy over clear sky irradiance at the camera, per channel, smoothed over 3 s; the engine multiplies `e_sky` (every consumer's `sky_w`) by it, so the sun term alone carries the cloud shadow. Limits: one ratio for all of the view, no directional shape (step two: clouds-0022) | `clouds.sky` |
| `clouds.shadow_map` (later, ADR 0037 alternatives) | 2 cascades, 1024 x 1024 `Rgba16Float` each, sun-space orthographic (20 km at about 20 m per texel, 200 km at about 200 m) | Hillaire/UE "beer shadow map": front depth, mean extinction, max optical depth (receivers inside or above cloud, light shafts) | `clouds.shadow` |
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

**Live field for other layers** (used by `weather` for rain shafts and local air, [ADR 0110](../../docs/decisions/0110-local-weather-air.md), and by `apps/stw`):
- `pass::SharedCloudState` = `Arc<Mutex<CloudState>>`, one per engine, made by `pass::shared_state`. `apps/stw` writes `frame`, `settings`, `params` and swaps the field with `set_field`. Other layers only read, and hold the lock no longer than it takes to copy values or make a bind group: the cloud passes lock it while they record.
- `CloudField::layout_entries(visibility)` and `CloudState::field.bind_entries()`: bindings 0 to 5 of `shaders/cloud_field.slang`. Make the bind group anew each frame, as `weather.map` does, or a `set_field` leaves the old weather bound. The per-frame words are written by the first cloud pass (`clouds.bake`), with the camera as anchor.
- `cloud_field.slang` (define `CLOUDS_SET`, the bind group index, before the include): `cl_column(o)` gives the three layers over a point, `cl_col_layer(c, l)` one of them (`z0`, `z1` in ellipsoidal m), `cl_weather_sigma(c, l, h, o, dcov, footprint, ice)` its extinction in 1/m, with `cl_height(o)` and `cl_dcov(o)` for the same point. `o` is metres from the camera in ECEF axes.
- `density::layer_tau(layer, land, params)`: vertical optical depth (no unit) of ONE layer where it is fully cloudy, 1.5 x water path / (density x effective radius), water and ice added. It is not multiplied by `cover`, and `CloudParams::deck_fraction` is not in it. Sum the layers for a column. It is the layer's mean, not an upper bound: fine cumulus takes its water from its own height. Users: `weather` (can it rain near here), `apps/stw` (sunbeam through a storm, light below the eye, height of the shadow plane).
- Not to change without `weather` and `apps/stw`: the binding numbers, the camera anchor, the units above. Known gap: the CPU `cloud_density` ignores `deck_fraction`, the GPU field applies it (task clouds-0037).

Tolerances other layers may rely on: CPU vs GPU density max absolute difference at most 1% of the maximum extinction in the test set; discrete decisions bit-identical; `cloud_sun_transmittance` shadow map vs CPU reference within 0.02 absolute.

## Budgets

ARCHITECTURE.md section 6 gives clouds **1.5 ms** at "the worst point of The Dive". This spec keeps 1.5 ms but questions the single line: the worst point for clouds (camera in or near the cloud layer, B1 to B2, where geometry is terrain plus forest-as-material) is not the worst point for geometry (grass and trees at B3 to B4, and the 1000 mph stress path at 100 m). A per-band split frees time where the frame is tightest.

- **GPU time, proposed:** `pass.clouds` p99 **<= 1.5 ms** on frames with camera distance above 1 km (B0 to B2), **<= 0.6 ms** at 1 km and below (B3 to B6). The 0.9 ms difference is offered to the geometry and vegetation lines at low altitude. Needs a `bench/budgets.toml` change with per-band lines and the lead's agreement (cross-cutting, see Open questions).
- **Basis.** Frostbite clouds: 1.60 ms at 1080p on Xbox One (half resolution, 16 samples, N = 2 scattering octaves, worst case looking at the horizon with 3/5 of the screen covered; Hillaire 2016, table 4). Horizon Zero Dawn: about 2 ms on PS4 after temporal reprojection, from about 20 ms without it (Schneider 2015). The RTX 4070 SUPER has about 27x the Xbox One's nominal FP32 rate (35.5 vs 1.31 TFLOPS; Ada's figure counts dual issue, so the real factor is lower, perhaps 10 to 15x). A Frostbite-class sky would cost roughly 0.1 to 0.2 ms here. Our extra cost is what neither game needed: orbit and limb views, fly-through with a non-reused near segment, every-frame half-resolution marching instead of 1-in-16, a secondary sun march, and terrain shadows over 200 km.
- **Bottom-up estimate (to be measured by S9):** 0.52 M rays x (64 primary samples + 40% in cloud x 64 x 6 sun samples) is about 110 M density evaluations x 3 texture fetches, about 340 M trilinear fetches; at roughly half the 554 GT/s bilinear rate (224 TMUs x 2.475 GHz) that is about 1.2 ms before empty-space skipping and early termination. So 1.5 ms is tight, not generous: S9 decides.
- **Split (provisional, B0 to B2 worst case):** `clouds.shadow` 0.10, `clouds.march` 1.00, `clouds.reconstruct` 0.20, `clouds.composite` 0.10, `clouds.sky` 0.05, margin 0.05. At B3 and below: march 0.35 (sky only, converged history, fewer steps), others unchanged.
- **Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at e08097b9; (a) at 1e2b7bcb, (b) at 40c8a450), all cloud passes:** Dive at 148 km 1.33 / 1.39 (a), 31 km 2.12 / 2.18 (a), 10 km 2.37 / 2.46 (b), 1.7 km 0.68 / 0.81 (b), 88 m 0.76 / 0.88, summit 0.43 / 0.57 (b); snow 5.84 / 6.67 (a), owner-lowsun 5.12 / 5.93 (a), blanche 3.94 / 4.67, vv014 3.83 / 4.79, olympus-air 3.56 / 4.40, vv001 2.96 / 4.30, owner 2.65 / 3.03. The RTX 4070 SUPER has not been timed on this build.
- **VRAM:** about 85 MB, budget 96 MB. Noise volumes: 128^3 RGBA8 (8.4 MB) and 32^3 RGBA8 (0.1 MB); two snapshots 100 MB uncompressed would exceed this, so snapshots are stored on the GPU as BC-compressed or u8-quantized textures (about 25 MB for two); half-resolution radiance, history x 2 and depth x 2 (about 16.5 MB); shadow cascades 16.8 MB; sky view and SH negligible; transient march buffers from render-core's pool. Measured after clouds-0010: snapshot field 74.9 MB (columns 66.4 MB as 4 x f16 per texel, noise 8.4 MB) plus the density clipmap 33.5 MB (256 x 256 x 64 layers `Rgba16Float`), about 108 MB before shadows: over the 96 MB line. Options: u8 column quantization (halves the 66.4 MB), or an `R8`/`Rgba8Unorm` clipmap (halves 33.5 MB; untested for banding).
- **Disk:** one weather snapshot about 50 MB raw, about 15 MB zstd (measured: 38.4 MB raw, 20.2 to 20.4 MB zstd); the default day at hourly resolution about 0.4 GB (measured 0.49 GB); layer budget 1 GB. Validation data (MODIS daily L3 for the default day, ISCCP monthly) lives under `bench/refs`, under 200 MB. The full 1991 to 2020 hourly archive (about 260,000 snapshots, about 4 TB) is never stored; days are fetched by the pipeline on demand.

## Metrics

The reference stack: **libRadtran** (DISORT, already used by `atmosphere`) for plane-parallel slab clouds with its Mie tables for water clouds, which tests the multiple-scattering approximation against exact radiative transfer with no renderer in between; **Mitsuba 3** (`volpath`, heterogeneous grid volume exported from our CPU `cloud_density`, tabulated Mie phase via `tabphase`, sun and sky from the atmosphere layer's radiances) for 3D lighting with identical geometry (ARCHITECTURE.md section 6b); **ERA5** and **MODIS** for data accuracy. Mitsuba and libRadtran run offline only and are never linked.

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| Upper sky horizontal detail | Millcreek May hold, 1080p | more structure at similar mean | 0.625 to 0.943 luma levels |
| `clouds.slab_reflectance_err` (physics): relative error of nadir and 60 deg reflectance and transmittance of a horizontally infinite homogeneous slab, tau in {1, 4, 16, 64}, sun zenith 0 and 60 deg, liquid r_eff 10 um, 3 wavelengths | `bench/scenes/clouds/slab` vs libRadtran DISORT 32 streams | <= 10% for every case (provisional; tightened to 2x measured noise after the first run) | not measured |
| `clouds.flip_vs_pathtraced` (lighting): mean FLIP per view, plus relative luminance RMSE over cloud pixels | `bench/scenes/clouds/cumulus-box` (8 x 8 x 4 km procedural cumulus field, 25 m voxels), 4 views: sun behind, side sun, backlit (silver lining), from below; vs Mitsuba 3 at 4,096 spp | FLIP <= 0.10, luminance RMSE <= 15% (provisional) | not measured |
| `clouds.cover_vs_source` (data accuracy, consistency with the input): area-weighted cloud fraction of the generated field, evaluated on the CPU at 1 km and aggregated to the 0.25 deg grid, vs the snapshot's low, mid, high cover | default snapshot, all cells | mean absolute error <= 0.03, max <= 0.10 | era5-2012-06-25T18, all 1,038,240 cells after calibration (clouds-0009, 4 iterations per state): MAE 0.0004 / 0.0004 / 0.0003 (low / mid / high); max 0.053 / 0.060 / 0.059 (pass; no cell above 0.10, poles included). Was max 0.27 / 0.25 / 0.28 with 570 cell-layers above 0.10, all poleward of 70 deg (clouds-0005). Uncalibrated: MAE 0.037 / 0.028 / 0.022, max 0.61 |
| `clouds.cover_vs_modis` (observation, report-only until a baseline exists): 1 deg cloud fraction vs MODIS MOD08_D3 / MYD08_D3 at matching local overpass times. **Measured against ISCCP-H HGG instead** (MODIS downloads need an Earthdata login), at matching 3-hourly UTC times | default day | target = ERA5's own score vs ISCCP-H: bias -0.002, r 0.64 (8 snapshots), r 0.76 for the daily mean (clouds-0004) | baseline only (ERA5 itself); generated field not measured |
| `clouds.size_distribution_slope` (statistics): power-law exponent of cloud horizontal sizes in the generated field between 1 and 100 km | default snapshot over the Pacific and the Great Basin | -1.66 +/- 0.2 (Wood and Field 2011) | -2.31 NE Pacific Sc (low), -2.32 Great Basin (mid), -1.81 tropical W Pacific (high); too steep: too many small clouds from the 1 to 2 km octaves (report only) |
| `clouds.lod_reflectance_delta` (consistency contract): mean reflectance per 5 km block of a 50 x 50 km area rendered at the B0 configuration from 300 km vs the B2 configuration from 20 km, downsampled to the same footprint | `bench/scenes/clouds/lod-pair` | <= 3% mean, <= 8% p95 | not measured |
| `clouds.temporal_err` (temporal quality): FLIP between the accumulated frame and a converged non-temporal render of the same frame (64x samples, no history); p95 over frames | `clouds-flythrough` path (proposed for `bench`: 30 km to 500 m above ground through a cumulus field over the Wasatch at k = 0.46 /s, then 3 s level in cloud at 447 m/s, then 1 s at R_max) | p95 <= 0.08 (provisional) | clouds-0010 defaults (baked clipmap, 24 far / 12 near steps, 2 sun samples): **0.055** (cloud pixels 0.067); the direct density with clouds-0006's 32 / 24 / 3 on the same build 0.063 (0.078). Earlier, clouds-0006, `clouds_bench temporal --quick` (the generator's flythrough over the densest node near Twin Peaks; 25 frames, reference 32 whole-ray samples, FLIP LDR): **0.065** default (cloud pixels 0.080); no history 0.072; sparse far update (`far_interleave` 4) 0.093 |
| `pass.clouds` GPU ms p99 (sum of the five passes) | `dive-orbit-to-valley`, `clouds-flythrough` (camera above 1 km) / `stress-1000mph-100m`, `twin-peaks-walk` (1 km and below) | <= 1.5 / <= 0.6 | clouds-0010 (bake + march + reconstruct + composite, `--quick`, every frame): L40S dive above / at or below 1 km **1.14 / 0.52**, `stress-1000mph-100m-glo30` **1.28 / 0.59** (pass); RTX 4070 SUPER (exclusive lock, clocks 2,475 to 2,850 MHz) dive **2.95 / 2.76**, stress **2.94 / 2.12** (fail; clouds-0006's configuration on the same run: 8.97 / 2.85). Earlier, clouds-0006 (march + reconstruct + composite; shadow and sky passes do not exist yet), L40S at 2,520 MHz, every 4th frame: dive above 1 km **3.61**, dive at or below 1 km **0.78**, `stress-1000mph-100m-glo30` above / below 1 km **1.57 / 0.86** (fail). The RTX 4070 SUPER is about 2.6x slower than the L40S on S9's in-cloud segment, so the reference machine is further over |
| `clouds.ground_irradiance_err` (physics, for `lighting-gi`): mean direct plus diffuse irradiance on the ground under the field | `cumulus-box`, sun 30 and 60 deg, vs Mitsuba | <= 10% | not run on `cumulus-box`. On the live field instead (owner stand, four hours, `examples/sky_truth.rs`): sky light on level ground 0.58 to 0.74 of the path-traced light before 2026-12-25, 1.00 to 1.07 after at three hours and 1.17 at sun 12 deg (live GPU, `e_sky`) |
| `clouds.orbit_scorecard` (clouds-0021, report-only): live-engine nadir stack at 3,000, 1,000, 300, 60 and 10 km over the Dive target (40.65 N, 111.80 W), 2012-06-25 18:00 UTC with `era5-2012-06-25T18`, fixed exposure, vs MODIS Terra true colour of that day on one ground grid (red channel). Per view: cloud fraction, block correlation (where), veil fraction, cloud/clear contrast, edge width, cell sizes, spectrum; across views: bias, mean difference and mask IoU of each view vs the next finer one | `tools/orbit/stack.sh` + `score.py` | engine within the MODIS spread per view; cross-scale IoU near 1 (provisional, the metric's own floor is not measured on real renders yet) | main / clouds-0021: contrast 300 km 1.51 / 2.14 (MODIS 2.91), 60 km 1.48 / 2.61 (4.82); veil 300 km 0.69 / 0.40 (0.25); block r 3,000 / 1,000 / 300 km -0.40 / -0.16 / 0.08 -> 0.59 / 0.34 / 0.45; cross-scale IoU 1,000 vs 300 km 0.87 / 0.57, 300 vs 60 km 0.26 / 0.30 |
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

## Literature adopted for the Valley View cumulus (clouds-0012)

These sources were read on 2026-12-11; slide-only decks are marked. Defects: (a) smooth plastic billows and bright bases, (b) cream tint, (c) uniform horizon row, (d) speckle, (e) fine/coarse calibration.

| Source | What we take | Defect | Status | Cost |
|---|---|---|---|---|
| Hillaire 2016, "Physically Based Sky, Atmosphere and Cloud Rendering in Frostbite", SIGGRAPH PBS course | energy-conserving step `(S - S exp(-sigma d)) / sigma`; 4 geometric sun samples; aerial perspective at the transmittance-weighted depth | (d) | in use since clouds-0006 | 0 |
| Wrenninge, Kulla, Lundqvist 2013, "Oz: The Great and Volumetric", SIGGRAPH Talks | multiple-scattering octaves (Oz defaults N = 8, a = b = c = 1/2; Hillaire's a <= b) | (a) | default path; clouds-0012 measured that 3 octaves lose the light diffused through tau 50 to 100, so the Valley View profile replaces octaves 1 and 2 with a two-stream diffusion source (Bohren 1987) | 0 |
| Jendersie, d'Eon 2023, "An Approximate Mie Scattering Function for Fog and Cloud Rendering", SIGGRAPH Talks | HG + Draine fit for droplet diameter (5 to 50 um): forward peak, silver lining; no glory or fogbow | (a) rim | in use (droplet diameter 17 to 24 um from r_eff) | 0 |
| Schneider 2017, "Nubis: Authoring Real-Time Volumetric Cloudscapes with the Decima Engine", SIGGRAPH Advances | in-scatter probability `0.05 + pow(density, remap(h, 0.3, 0.85, 0.5, 2.0))`, `pow(remap(h, 0.07, 0.14, 0.1, 1.0), 0.8)`: diffused light weaker at bases and edges | (a) | clouds-0012 step 3, on the diffusion term | under 0.1 ms |
| Schneider 2022 "Nubis, Evolved" and 2023 "Nubis Cubed", SIGGRAPH Advances (slide text only) | distance-to-surface stepping `max(sdf, sqrt(dist) 0.08)` with fine steps inside the shell; noise mip by distance `log2(1 + dist k)`; density sharpening `pow(d, 0.3 to 0.6)` | (a), (d) | next: our s is an approximate distance to the edge | expected neutral or cheaper (Nubis: 10 ms to 2.2 to 4 ms) |
| Kallweit et al. 2017, "Deep Scattering", ACM TOG 36(6) | diagnosis: thick-cloud radiance depends on density at many scales around the point; a single sun-ray tau misses edge darkening and the white interior | (a) | informs the in-scatter term; the network is offline (6 s per frame) | n/a |
| Högfeldt 2016, "Convincing Cloud Rendering", Chalmers MSc | the Frostbite scheme (half resolution, temporal 5%) | n/a | consistent with ours | n/a |
| Neggers, Jonker, Siebesma 2003, J. Atmos. Sci. 60 | shallow cumulus size distribution N(l) ~ l^-1.70 up to a scale break of 400 to 1,250 m (Benner and Curry 1998: -1.98) | (c) | next: cloud cells with power-law sizes, matched to ERA5 cover | about 0 (2D) |

No source treats (b) physically: at albedo about 1 the cloud takes the illuminant colour, so (b) was the camera white balance (atmosphere-0014). For (e), no published method exists. The proposal is to calibrate mean transmittance, not mean extinction, per cover and footprint, offline.

## CPU/GPU tolerance of the fine shapes (clouds-0012; lead decision 2026-12-11)

With `CloudParams::fine_shapes`, the GPU density may differ from the f64 CPU reference by up to 3% of the maximum extinction (`tests/gpu_density.rs`). The default path stays at 1%. This is a continuous value (rule 3). Discrete decisions are unchanged and bit-identical, because which snapshot cells hold cloud comes from the snapshot and the integer-hashed noise tables.

Measured worst case (L40S): 1.26% of the maximum at footprints below 100 m, at 1 or 2 points of 200,000. The cause is f32 placement of the column point: R_COV x 6e-8 is about 0.4 m. The cumulus edge distance s inherits that error, and the 8 m edge ramp turns it into a few percent of density. In the image this is a shift of the cloud surface by at most 0.4 m. At the nearest cloud from the Valley View standpoint (base 4.3 km above the eye), a full-resolution pixel is 2.8 m (fov 40 deg, 1080 rows), so the shift is 0.14 pixel.

Approved bound (lead, 2026-12-12): the fine-shape parity may reach 10% of the maximum with at most 10 of 200,000 points above 1%. Reasoning: the residual comes only from the cumulus edge ramp (8 m), where a surface shift of about 1 m (f32 placement of the column point times a steeper edge field) turns into a few percent of density at a handful of points; at the nearest Valley View cloud a pixel is 2.8 m, so the shift stays sub-pixel. The cumulus cell field that needed it (max 7.6%, 3 points above 1%; gallery 930) was reverted for its look, so the test keeps the tighter bound above until a field that needs the 10% lands.

## Integration note for `apps/stw` (clouds-0006)

The engine wiring belongs to render-core-0010 (owner of `apps/stw`); clouds does not edit it. What the app needs:

1. **Build:** `stw-clouds`'s `build.rs` compiles `shaders/{march,reconstruct,composite,field_probe,bench}.slang` with slangc from `$SLANGC` or `$STW_DATA/tools/slang/2026.23.1/bin/slangc` (the build fails if neither exists).
2. **Load once:** `Snapshot::read_file(...)` (default `$STW_DATA/derived/clouds/snapshots/era5-2012-06-25T18.stwc`), `CloudNoise::new(&layer_seed(NP_WORLD_SEED))`, `calibrate::calibrate_cached(&mut snapshot, &noise, dir, 4, threads)` (cache under `$STW_DATA/derived/clouds/calibration`; about 14 min on 12 threads the first time, 0.1 s after), then `field::CloudField::new(gpu, &snapshot, &noise)` (74.9 MB VRAM).
3. **Graph:** after the atmosphere passes, `pass::import_clouds(&mut graph, gpu, w, h)`, `let state = pass::shared_state(field, Arc::new(noise), CloudParams::default())` (settings in `state.lock().settings`; set `state.lock().frame.width` and `.height` first, the history textures are sized from them), then `for p in pass::cloud_passes(gpu, state.clone()) { graph.add_pass(p); graph.set_timing_group(name, pass::TIMING_GROUP) }` for `pass::PASSES` (`clouds.march`, `clouds.reconstruct`, `clouds.composite`; group "clouds"). Register them after `atmosphere.composite`: the composite blends into `color.hdr` (src One, dst SrcAlpha) and reads `vis.depth`. They replace the `clouds.march` placeholder slot.
4. **Per frame,** before `run_frame`: `state.lock().frame = CloudFrameInput { camera_ecef, view_proj (camera-relative, f64), fov_y_rad, width, height, pre_exposure, seconds_since_snapshot, velocity_mps, frame_dt_s, reset }`. `velocity_mps` sets the near segment length (50 x |v| x dt, at most 5 km). Set `reset = true` on the first frame of a path, after a teleport, and after a resize (history is otherwise reprojected).
5. **Settings:** `CloudSettings::default()` is S9's configuration (32 far steps, 24 near, 3 sun samples, alpha 0.1, every pixel's far segment every frame). `far_interleave = 4` (one pixel per 2 x 2 block per frame) saves about 23% of the worst frames at temporal_err p95 0.093 instead of 0.065. Over budget either way (Metrics).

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
10. **Where calibration runs.** Matching each 0.25 deg cell's cover needs per-node threshold offsets solved against the noise (12 min for the globe on 12 CPU threads under load; 14 min with clouds-0009's 4 iterations per state). Options: compute in the pipeline and ship the offsets with the tile (4 more f16 per layer per column, about +6 MB raw), or solve on the GPU at load in clouds-0006. Either way the offsets depend on the noise seed, so they are part of the world identity.
11. **Polar cells.** Resolved by clouds-0009 (see Log): the cause was the calibration's Newton slope, not the grid or the data, and the per-cell max gate now holds over all cells, poles included. Still open: the lat-lon cell is a poor unit at the pole (a row-1 cell is 28 km by 120 m), so the gate there checks near-1D slivers. An equal-area check poleward of 70 deg would test what a viewer sees; not needed for the gate.
12. **Vertical walls.** Coverage noise is 2D per column (S9's fix), so cloud sides are vertical, and base and top are bilinear tents between snapshot nodes (visible in `gallery/2026-12-10/350-clouds-wasatch-xsection.png`). Erosion noise softens edges only at 200 to 800 m scales; cumulus shape needs a 3D shape term in clouds-0006 or later. **Partly addressed by clouds-0012** at footprints below 500 m (cumulus domes with billows for low and mid layers over land, lens-shaped sheets for the high layer; see `density.rs`). Still open: (a) the cumulus optical depth is adiabatic (sigma 0.1 /m at 1 km above the base), not the snapshot's water path, so the coarse (stratiform, tau_L) and fine (cumulus) representations do not share a mean optical depth across the 250 to 500 m footprint fade; a pop may show when descending through that band (not measured); (b) the cumulus/stratiform type rule (land, cover below 0.6) is provisional until convective indicators (CAPE, convective precipitation) are ingested; (c) projected cover with billows is not calibrated (the column fraction without billows is).
13. **High cover without ice water.** In 7 to 9% of nodes ERA5 has high cloud cover but almost no ice water in the layer (`layer2_cover_without_water` in the tile manifest); the generated cloud there is optically very thin. Accepted as ERA5's own state for now.

## Log

- 2026-12-10: spec written (claude-agent-clouds). Decisions: ERA5 weather snapshot (CC BY 4.0) instead of a climatology as the macro input, climatology for validation; one band-limited density function and ray marcher for all bands with 3D ECEF noise; Wrenninge octaves fitted to libRadtran slabs and Mitsuba 3; half-resolution marching with temporal reuse plus a non-reused near segment for fly-through. Budget 1.5 ms above 1 km, 0.6 ms below (proposed split). Spike S9 and tasks 0002 to 0008 created. M0 to M1.
- 2026-12-10/11: clouds-0002 reference tables (claude-agent-cloudref), in `bench/refs/public/clouds/` (2.2 MB; README there lists inputs, checks and what clouds-0008 must match). libRadtran 2.0.6 DISORT 32 streams, slab 2 to 3 km, r_eff 8.5 / 10 / 11.8 um, tau 1, 4, 10, 16, 32, 64, 100, 128 (thick cases added for clouds-0008), sun zenith 0 / 30 / 60, 41 wavelengths 380 to 780 nm, view zenith 0 to 75 deg x 5 azimuths, plus the reference-atmosphere case with and without aerosol. `wc_properties` crashes uvspec 2.0.6, so the same MIEV0 moments go in through `wc_file moments`. Independent CPU Monte Carlo at tau 16, sun 0: flux 0.13%, 50 of 52 radiances within 1.5%, exact backscatter 2.1%. Mie phase at 0.1 deg from an independent BHMIE agrees with MIEV0 to a median 0.5%. Findings: (1) the Jendersie and d'Eon 2023 published fit misplaces 13 to 14% of scattered energy and overstates g by 0.013; a refit halves that. (2) DISORT's exact-forward transmitted radiance is wrong for tau 4 to 16 (negative or 40x low), so `clouds.slab_reflectance_err`'s "nadir transmittance at sun zenith 0" must use the 10 deg view instead (the README states the filtering rule). (3) Two-stream R is within 3% for an overhead sun at tau >= 10 but 23 to 57% off at sun 60 and thin cloud. (4) The clouds are grey to 2% over 440 to 680 nm for tau >= 10.
- 2026-12-11: clouds-0004 and clouds-0005 to review (claude-agent-clouds2). Weather from Google's anonymous ARCO-ERA5 Zarr (no CDS account needed or created; CC BY 4.0); default day 2012-06-25 18 UTC by the deterministic `pipeline/clouds/select_day.py`; 24 hourly tiles of about 20.3 MB, cover round trip MAE <= 0.0007. An epoch bug (ARCO time index 0 is 1900, not 1940) made the first selection and download 40 years wrong; caught by the ISCCP baseline and fixed with an assertion against the store's time axis. Crate `stw-clouds`: decoder, f64 `cloud_density`, per-snapshot coverage calibration (MAE 0.03 -> 0.001; polar cells still fail the 0.10 max), Slang port. ISCCP-H replaces MODIS for the baseline (Earthdata login). Maturity stays M1 until clouds render.
- 2026-12-11: clouds-0009 to review (claude-agent-polar). **Root cause of the polar cover_vs_source failure:** the calibration's Newton step divided each cell's error by the *global* slope of cover vs threshold offset, pdf_D0(thr). That is right on average, but a lat-lon cell narrower than the 8 km coverage octave (2.4 km wide at 85 deg, 120 m in row 1) holds a small, correlated sample of the coarse octaves, so its realized slope departs from the global one. Measured realized/global ratio (`examples/polar_diag.rs`, DIAG_SLOPE): 85 to 90 N p05 0.31, p95 1.77, max 3.45, 2% of cells above 2; 35 to 40 N p05 0.72, p95 1.35, max 1.89, none above 2. Where the ratio exceeds 2 the step overshoots by more than the error and the cell oscillates forever, so more iterations made the max worse (0.267, 0.270, 0.307 at 3, 4, 6 iterations on 84 to 90 N). Not the main cause: ERA5 pole rows (failures were spread over 70 to 90 N; row 0 had the most, 71 of 4,320 cell-layers, but not the largest errors, and its 1,440 equal values are consistent; its secondary problem is the stencil, below), cell-area weighting (metric and calibration share the same cos-weighted sample grid), cube-cell resampling (coverage noise is sampled on the sphere in ECEF; nothing is resampled at the poles). **Fix:** `measure` also returns each cell's realized slope (analytic, -dp/d(offset) from the CDF table, same pass, no extra noise samples), and the step uses max(realized, global): the step never exceeds the old one and shrinks where a cell is steeper than average. Pure realized slope diverged (cells in a flat tail jump to the other tail; max 0.93); a floor of 0.5 x global still overshot (0.52). Iterations per state 3 to 4 (the default in `cover_vs_source`). That alone gave full-globe max 0.075 / 0.060 / 0.059, with the worst cells in the pole row (row 0 MAE 0.0047, 3x its neighbours): the deconvolution stencil [1/8, 3/4, 1/8] is not the cos-weighted mean of a pole half-cell (own node 2/3, not 7/8). Per-row cos-weighted latitude weights (`lat_stencil`, within 0.003 of the flat stencil equatorward of 85 deg) fixed that: row 0 max 0.075 to 0.026. Final full globe: max 0.053 / 0.060 / 0.059, MAE 0.0004 / 0.0004 / 0.0003, no cell above 0.10; calibration 817 s on 12 threads under load (was 693 s with 3 iterations). Synthetic block test max 0.012 to 0.005; band-limiting unchanged (0.35%); GPU parity unchanged (synthetic calibrated 0.035% / 0.043%, ERA5 0.36% / 0.13%); size-distribution slopes unchanged. Map: `gallery/2026-12-11/520-clouds-polar-cover-error.png`.
- 2026-12-11: clouds-0003 references, tiers 1 and 2 (claude-agent-cloudref): S9's cumulus density exported to an 8 x 8 x 4 km Mitsuba volume (deterministic hash), sun and sky from libRadtran, volpath depth 20,000 with the clouds-0002 Mie phase; views descent-sunbehind, side-sun, backlit, valley-up, inside, plus ground irradiance at sun 30 and 60. Rendered on the rented L40S (local GPU kept free). Findings: 2 x 256 spp leaves 37 to 48% per-pixel noise on cloud pixels, so even the 4,096 spp reference keeps about 8% and the luminance-RMSE metric (15%) should use binned pixels; the cloud is box-shaped from the side (S9 density fills 86% of the columns, flat top at 5.4 km); under the cloud at sun 60 the ground gets 101 W/m^2 (Y) vs 174 clear. The inside view (re-rendered after a sensor-medium fix) is the noisiest: FLIP 0.21 between halves, so use its region mean. Tier 3 (4,096 spp, about 6 to 10 L40S hours) is parked until the lead approves the pod hours; task in review with tiers 1 and 2. Numbers in `bench/refs/public/clouds/`.
- 2026-12-11: clouds-0006 to review (claude-agent-clouds3). The march, reconstruct and composite passes run in render-core's frame graph after terrain and `atmosphere.composite` (`src/pass.rs`, `src/field.rs`, `shaders/march.slang`, `reconstruct.slang`, `composite.slang`), driven by `examples/clouds_bench.rs` on The Dive paths with real terrain and the ERA5 snapshot. Half-resolution march with a near segment marched every frame (50 x |v| x dt, at most 5 km) and a far segment reprojected by its transmittance-weighted depth with a 3 x 3 clamp; aerial perspective from `atmosphere` applied after the merge; rays stop at `vis.depth` (nearest of the 2 x 2 render pixels); the density is the same band-limited function as the CPU (texture backend: noise as RGBA8 3D, snapshot columns as 8 f16 layers, calibrated offsets). **Budget fails** (L40S at 2,520 MHz, every 4th frame, march + reconstruct + composite): `dive-orbit-to-valley` above 1 km p99 3.61 ms (budget 1.5), at or below 1 km 0.78 (0.6); `stress-1000mph-100m-glo30` (the WGS84 copy; the flat-earth file does not parse on WGS84) 1.57 / 0.86. S9's fallback config costs 2.6x more on the RTX 4070 SUPER than on the L40S, so the reference machine is about 2.6x further over. Worst frames: descending through the mid layer over Twin Peaks at 1 to 3.7 km/s (AGL 4 to 5 km), where the near segment (24 steps, up to 1.8 km, all in cloud) is 55% of the cost. Per density sample this is about 10x S9 (S9: one layer, 5 texture fetches; here: 3 layers, up to 5 coverage plus 3 erosion octaves with 15 parameter words each). Tried (experiments.jsonl): parameter words in a uniform buffer +29% (reverted), coverage early-out at eps 0.01 +14% (reverted), sun footprint x2 -4%, per-pixel far interleave -3% (warp divergence), quarter-size far dispatch -23% (kept as `far_interleave`, off by default), 2 sun samples -23%, 24/16 steps -30%; 16 far / 8 near / 2 sun with interleave reaches dive 1.05 / 0.41 and stress 0.63 / 0.46 on the L40S. The path to budget is a cheaper density, not fewer steps: bake coverage (the expensive part) into a camera-centred 3D clipmap at low rate and march that (S9 cost class). **temporal_err** p95 0.065 (cloud pixels 0.080) vs no history 0.072, on the generator's flythrough (25 frames, FLIP vs 32-sample whole-ray reference). The first sparse-update run showed 0.29: stale pixels took the merged depth from their own empty far depth, so aerial perspective at 1e12 m painted sky over cloud; fixed. **Robustness:** 0 non-finite pixels on every frame of both paths and the flythrough; history resets at path start; all 10 gallery frames hash-identical across two runs after the shot renderer streams terrain on a first pass (2 of 10 differed before through terrain page timing, not clouds). Texture backend vs the f64 CPU density, 200,000 points: mean error 0.003 to 0.010% of max extinction, max 0.9 to 11% at 182 points (8-bit noise and hardware trilinear at coverage edges); the buffer backend's parity test is unchanged. Composite order verified by the frame graph's execution order. **Look issues:** a dotted fringe where cloud meets terrain (824: the half-resolution upsample at the intersection), vertical cloud walls at snapshot cell edges (open question 12), speckled coverage at 400 km (821). Maturity stays M1 until the budget holds. VRAM: field 74.9 MB plus about 33 MB of half-resolution targets at 1080p (march_aux is RGBA32F, 8.3 MB, and could shrink).
- 2026-12-11: clouds-0010 to review (claude-agent-clouds4). **Baked density clipmap** (`src/clipmap.rs`, `shaders/clipmap.slang`, `shaders/bake.slang`, new pass `clouds.bake` before `clouds.march`): 8 camera-centred levels of 256 x 256 columns x 32 height slices, texel 25 m x 2^L, on the gnomonic tangent plane of a frame anchor (re-anchored after 1,500 km) with height above the ellipsoid; 4 slices per `Rgba16Float` texel in one 256 x 256 x 64 array texture (33.5 MB), toroidal, hardware bilinear across, manual lerp in height. Each level's height range comes from the snapshot (`CellRange`: min base and max top of the cloudy cells around it, 3 x 3 neighbours, +-20 m) and its slice spacing is the finest power-of-two fraction of the texel that fits (hysteresis). Refresh is incremental: scrolled slabs coarse first, then full bakes in row chunks, then advection rows (1 in 32 frames), at most 2^20 texels per frame; p50 123k texels, bake pass p50 0.03 ms, p99 0.11 to 0.22 ms. The march uses a level only when its texel is at most 4x the sample footprint (`max_coarsening` 2 octaves) or it is level 0 or 1; otherwise the direct density (without that cutoff, 10 to 30 km views were blurry, because 256 columns force 4 to 16x the footprint there). A column clear-air reject runs before the lookup. **Defaults now 24 far / 12 near steps and 2 sun samples** (was S9's 32 / 24 / 3): with baked samples the near segment's step count is the cost, and 12 near steps is what fits 0.6 ms. **Results** (`--quick`, every frame): L40S dive 1.14 / 0.52 ms above / at or below 1 km (was 3.61 / 0.78), stress path 1.28 / 0.59 (was 1.57 / 0.86): pass. RTX 4070 SUPER (exclusive lock, 2,475 to 2,850 MHz, desktop in use): dive 2.95 / 2.76, stress 2.94 / 2.12: fail; the old configuration measured 8.97 / 2.85 on the same run. At the ground the 4070's march is 1.70 ms and does not move with all levels baked (1.58), the quality cutoff, or the column refetch distance; only halving the far rays (`far_interleave` 4) halves it (0.87 ms), so the 4070 ground band is bound by the far march itself, 2.6 to 5.3x slower than the L40S. `--clouds` stays off by default in apps/stw. temporal_err p95 0.055 (cloud pixels 0.067), better than the direct density's 0.063 on the same build. Baked vs direct density (200,000 points per camera, `clouds_bench parity --baked`): mean 0.05 / 0.07 / 0.52% of max extinction (Twin Peaks / above the deck / in cloud), max 21 / 46 / 59% at single cloud-edge points, where a 25 to 100 m trilinear texel meets a sharp coverage edge. **Look fixes:** the dotted fringe where cloud meets terrain (823, 824) and the bright lines in 827 were one bug in `reconstruct.slang`: a pixel whose fresh far segment was empty (depth 1e12 m) but whose history was cloudy got far weight, so aerial perspective at 1e12 m painted sky over it; the far part now gets no weight without a depth. The far segment is skipped when the near segment is opaque (T < 0.01) and marked stale. Orbit speckle at 400 km is gone inside the baked region (smooth clipmap) but not outside it; its cause is the coverage remap thresholding noise at footprint scale, a density-model change. Vertical walls at snapshot cell edges are the 2D coverage noise extruded per column (Open question 12), not touched. All 10 bench shots: clouds hash identical over two runs, 0 non-finite; one composite colour hash (829, terrain at 1 km) differed, the terrain page timing seen in clouds-0006. VRAM now about 108 MB (see Budgets). Gallery 880 to 882.
- 2026-12-11: clouds-0011 to review, budget **not met** (claude-agent-clouds5; session cut short by the lead). **Regional shell tiers** in `clouds.march` (`pass::REGION_M`): within 20 km and 200 km of the camera a ray is clipped to the lowest base and highest top of the snapshot cells there (`CellRange::query`), beyond to the global shell (0 to 20,004 m for era5-2012-06-25T18, which made every terrain pixel near the ground march both segments through clear air). RTX 4070 SUPER, dive-orbit-to-valley-wgs84 `--quick`: at-or-below-1 km p50 1.74 -> 0.54 ms, frames below about 400 m AGL 0.53 ms (were 0.85 to 2.03); p99 unchanged at 2.03 because from 1 km to 450 m AGL the camera is still inside the regional range (3.3 to 20 km: a high layer tops out at 20 km near Twin Peaks). Cleanups with the same math: phase state as vectors (an array indexed by the runtime octave count goes to local memory), sample height from per-ray constants; both within the 4070's 13% run-to-run noise. Best measured on the 4070 (clock-normalized, 2 runs): defaults 3.42 / 2.09 ms above / at or below 1 km, `--interleave 4 --near 8` 1.90 / 1.13 (budget 1.5 / 0.6); L40S heavy window 1.42 / 1.07 and 0.79 / 0.56. In-layer cost split: far 60%, near 25%, a setup floor (about 0.35 ms on the 4070 with every segment empty; not occupancy), bake 0.16 to 0.38 ms while scrolling. temporal_err, live-app stills and VRAM not re-measured; `--clouds` stays off. Next steps in the task file (adaptive far interleave by projected cloud motion, per-layer regional ranges, a compacted march over non-empty pixels).
- 2026-12-11: clouds-0003 tier 3 (owner approved) paused part-way for a session reset: 422 of 608 passes; descent, side-sun, backlit at 2 x 2,048 spp, valley-up 3,264; 186 passes left (mostly the inside view), resume command in the task file. Finding: 8x more samples cut per-pixel RMSE only from 37-48% to 35-43% because about 1% firefly pixels dominate it, so compare with FLIP or a robust statistic (README in `bench/refs/public/clouds/`).
- 2026-12-11: clouds-0012 to review (claude-agent-clouds6). Valley View cumulus from the ground. **Real sky at 21 UTC:** METAR KSLC 2153Z: FEW090 BKN120 with distant towering cumulus. That is a mid-level deck at about 4.9 km MSL. ERA5 cover is 0.11 at the node and 0.24 in the surrounding box, low-biased against the METAR. Per the lead, that deck is not chased. **What changed:**
  - **Boundary-layer cumulus snapshot.** `pipeline/clouds/bl_cumulus.py` builds `era5-2012-06-25T21-blcu`. Bases sit at the lifting condensation level from ERA5 T2m/Td2m (31.5 / 2.5 C), 5.6 km above the ellipsoid. Cover comes from where the mixed layer reaches the LCL. The cover and depth rules are PROVISIONAL (chosen, not fitted). The mid layer is removed.
  - **Fine shapes** (`CloudParams::fine_shapes`, opt-in) below 500 m footprint: cumulus domes with billows, and lens sheets for the high layer.
  - **Thick-cloud lighting** (`CloudSettings::thick_light`): a two-stream diffusion source plus a surface search on entering cloud.
  - **`--clouds-profile valley-view`.** It is on automatically with `--stand`. Settings: 64 far steps, 4 sun samples, no clipmap, plus both features above.
  - **Billow phase fix.** GPU billow octaves had the wrong anchor phase. CPU/GPU parity error was 97% before the fix and 0.85% after.

  **Results:**

  | Metric | Before | After | Real photos |
  |---|---|---|---|
  | Sunlit cloud / sky luminance (p95) | 2.4 | 5.7 | 6.0 |
  | cmmd_clip | 3.01 | 2.60 | |
  | fid_inception | 277 | 210 | |
  | kid_dino | 2.38 | 2.65 (worse) | |

  Cost, `clouds` group p99: 2.81 ms on the L40S and 5.89 ms on the 4070 SUPER; the whole-frame GPU p99 on the 4070 SUPER was 7.6 ms. The Dive default is unchanged by construction: both features are gated off and all tests pass.

  **Open:**
  - Overhead undersides look smooth.
  - Bright speckle near the horizon (step undersampling of small far clouds).
  - Aerial perspective on far clouds not verified.
  - No cloud shadows on the ranges yet (needs a shadow output; cross-layer).
  - Fine/coarse mean extinction is 2.4x apart (Open question 12a).

  Gallery 920, 921, 922.
- 2026-12-12: clouds-0012 after step 4 (claude-agent-clouds6).
  - **Fixes (merged).** Dark edge speckle (reconstruct, 926); see-through tunnels (inward billow push capped, 927); woven step pattern (skin steps across step boundaries, profile 128 far steps, 928).
  - **Reverted after the lead's owner-view review (gallery 932/933, rework 934).** The early billow fade (929), the cumulus cell field (930, 126 to 339 clouds in 40 x 40 km) and the brighter "dull" lighting (931, shaded/sky 1.55 to 2.38) improved their metrics but turned the clouds into smooth paper-white blobs and exposed the high layer's lens sheets. Main's look is the bar: cauliflower relief wherever it is over about 2 px and grey flat bases.
  - **Step-count bias, measured on the TAA-accumulated image** (per-frame jittered step offset already in, warm 96, fixed exposure): at 128 steps the bright parts are 1.5 to 6.5% darker than at 512 and the shaded ones 0 to 3.9% lighter. Not fixed: a thin-piece hit compensation changed it by under 0.5 points, so missed thin pieces are not the cause; 256 steps (1.5 to 2%) is not affordable.
  - **Lighter bases (935, 936).** The Nubis base in-scatter probability is now 0.5 instead of 0.1 (`CloudSettings::base_vprob`, all profiles; acts only with thick lighting, so the Dive is unchanged). Fixed exposure at Valley View: shaded/sky 1.31 to 1.61, bright/sky 5.62 to 5.53 (photos 2.57 / 6.00); the base stays flat and distinct. Physical model: clouds-0013.
  - **Tools:** `tools/valley/{sizes.py, dull.py, stepbias.py, fixed_exposure_stills.sh}`, plus `valley_view sizes` and `noisestats`.
- **2026-12-12 clouds-0015 (claude-agent-clouds15): cumulus seen from above.** Seen from 7.8 to 10.3 km at golden hour (gallery 1192), main's big cumulus were mesas. `cumulus_sigma` capped the dome at the layer depth (`min(dome, thick)`), so every column more than 600 to 1,780 m inside the edge (blcu depth 800 to 1,500 m) had a flat, smooth, grey top that the horizontal billows could not touch. This is invisible from the ground. The fix is a power-4 smooth cap at 0.6 to 0.85 of the depth, growing with distance from the edge over 2 km, plus a vertical billow push on the top: 0.6 x (the 200 m and longer octaves + 0.3 x the fine ones), faded in over the upper dome. It adds no fetches (`billow_split`). Mirrored in `density.rs`, `clouds_common.slang` and the parity SPIR-V. Scores (`tools/above/score.py`, medians of 4 live-engine views vs 7 CC photos): crevice contrast 0.366 to 0.410 (photos 0.422); lit top/background 8.44 to 7.98 (photos 4.99, confounded by ground albedo); silhouette box dimension unchanged, 1.157 to 1.148 (photos 1.275), which is the next climb (edge erosion). Cost on the L40S, clouds p50: +0.06 ms above the deck (6.80 to 6.86), +0.08 ms at the owner view (5.31 to 5.39), clocks at 2,520 MHz. Owner view (1194): tops sprout turrets and are less slab-like, with some small detached fragments. The parity test now allows 1 in 10,000 fine-shape points past 3%, because f32 billow rounding moves the turret surface by a metre or two (ERA5: 5 of 200,000 points; lead to ratify). Tried and reverted: an inverted vertical push (round crests), which gave cracked-plate tops. Golden-hour white balance: `--stand` uses scene AWB, which takes bright-cloud R/B from 1.39 (d65) to 1.18 (1195): for camera-optics-0014.
- **2026-12-12 clouds-0018 (claude-agent-clouds15): fragments and silhouettes from above.**
  - **Fragments, fixed (gallery 1242).** The spiky thin columns and detached puffs beside big clouds (lead, gallery 1194) came from clouds-0015's upward top push at the cloud's edge: the push pinched off islands. The upward part now fades in over 150 m inside the coverage outline (`CU_TOP_LIFT_IN_M`). Turrets inside clouds are unchanged. Cost neutral: L40S clouds p50 6.86 to 6.85 ms from above, 5.40 to 5.38 ms at the owner view. In the owner view, fragments near big clouds went from 7.21 to 7.09 per 10,000 px; the visible change is larger than this number suggests.
  - **Silhouettes, not fixed.** The whole-frame edge D turned out to be dominated by the count of small distant clouds, so `score.py` now also reports `edge_D_big`, the box dimension of big-cloud outlines only. Main 1.108, photos 1.192, branch 1.095. Rendering at 1920 instead of 1280 changed nothing, so the smoothness is in the shape, not the pixels. Three cheap billow changes did not move it and are reverted:
    - fine octaves 1.5x: 1.114, with more fragments;
    - deeper bays at the outline: 1.095;
    - vertically stretched billows: 1.112, with vertical curtains from the side.
  - Likely cause: seen from above, the outline is the union of the horizontal sections at all heights, and the 3D billows fill each other's bays. Rounded lobes with deep cusps (cellular or Worley erosion, as in vitrine) would keep the bays. That needs a new noise channel and more fetches: clouds-0019.
- **2026-12-12 clouds-0011 (claude-agent-clouds15): a 3.4 ms per-pixel floor removed.**
  - **The floor.** At the owner view, `clouds.march` was 5.31 of the 5.4 ms. It cost 3.4 ms even with 8 far steps, 3.7 ms with the march body removed (return after `ray_setup`), and 3.8 ms looking at the ground with no ray reaching a cloud. It scaled with the pixel count (1.47 ms at 960x540, 13.2 ms at 4K).
  - **Cause.** The Slang SPIR-V of `march` held 180 function-scope arrays: 40 `ClLayer[3]` copies of the column, 30 copies of the billow wavelength table, 60 `float[4]`, and others. They came from runtime-indexed locals (`c.L[l]`, `CL_CU_BILLOW_LAMBDA[j]`, the coverage weights `w[s]`) in code inlined at every call site, and naga zero-initialises every local at kernel entry.
  - **Fix.** Wavelengths are computed as `8000 / 2^k`, `800 / 2^j` and `1600 / 2^j` (exact in f32). Layers are read through `cl_col_layer` with constant indices. Only the small loops are unrolled. The march now has 0 function-scope arrays and 86k SPIR-V lines (was 81k). Unrolling everything (305k lines) took the driver over 280 s to compile, so that was rejected.
  - **Result** (L40S, exclusive lock, 2,520 MHz):

    | View | Before | After |
    |---|---|---|
    | Owner view, clouds p50 | 5.38 ms | 3.93 ms |
    | vv014, clouds p50 | 4.13 ms | 2.46 ms |
    | Floor with 8 far steps | 3.42 ms | 1.01 ms |
    | Dive frames 2240 to 2960, p50 | 3.75 ms | 0.22 ms |
    | Dive frames 2240 to 2960, p99 | 4.22 ms | 1.15 ms |

    The Dive "before" is the pod's main binary.
  - **Image.** The owner view is bit-identical. vv014 differs from main by 0.64/255 on cloud pixels, against 0.55 between two runs of the branch. Dive stills differ by a frame mean of 0.01 to 0.02.
  - **Still open.** The 4070 SUPER is not measured (local GPU down). Lesson for every Slang layer: no runtime-indexed local arrays in hot shaders. Check with `slangc -target spirv-asm | grep "OpVariable.*Function"`.
- **2026-12-12 clouds-0011, step 2 (claude-agent-clouds15): parameters from a uniform buffer.**
  - **Change.** The texture backend (`cloud_field.slang`: the march, bake and probes) now reads the 707 parameter words from a uniform buffer, under `CL_PARAMS_UNIFORM` with `CL_PARAM_VEC4 = 177`, checked by a test. That covers 15 words per noise octave per sample, at addresses that are the same for the whole dispatch. The storage-buffer path stays for the parity kernel (`clouds.slang`).
  - **Result** (L40S, clouds p50):

    | View | Before | After |
    |---|---|---|
    | Owner view | 3.93 ms | 3.35 ms |
    | vv014 | 2.48 ms | 2.25 ms |
    | Dive frames 2240 to 2960, p99 | 1.15 ms | 1.06 ms |

    The owner view is bit-identical.
  - **Breakdown at the owner view** (before this step): 0.67 ms with every primary density forced to 0 (ray setup and empty steps). The rest is work behind cloud hits, and sun lighting is about 1.6 ms of it: 2.32 ms with `cl_light` constant. With `thick=0` (no surface bisection and skin) it is 2.03 ms.
  - **Not the cost:** halving the billow octaves saves nothing.
  - **Slower, reverted:** force-unrolling the billow loop, and a single `march_seg` call site (the SPIR-V shrinks from 1.55 to 0.65 MB, but the kernel is slower).
- **2026-12-12 clouds-0011, step 3 (claude-agent-clouds15): lane-coherent march loop.**
  - **Change.** The surface bisection (6 probes), skin sub-steps (up to 8) and step remainder (clouds-0012) used to be nested loops inside one step, run by the few lanes that hit a cloud surface while the rest of the warp waited. They now run as further iterations of the step loop: a 4-state machine with at most one density sample and one lit sample per iteration, through single call sites. Per lane the samples, their order and the arithmetic are unchanged.
  - **Result** (L40S, clouds p50):

    | View | Before | After |
    |---|---|---|
    | Owner view | 3.35 ms | 2.41 ms |
    | vv014 | 2.48 ms | 2.14 ms |

    The owner view is bit-identical. vv014 is within its run-to-run noise.
  - **Cost.** The empty-step overhead rose from 0.67 to 0.74 ms at the owner view. On the Dive (frames 2240 to 2960, mostly clear) clouds p50 went from 0.22 to 0.31 ms and p99 from 1.15 to 1.13 ms.
  - **Rejected.** 2 sun samples in the skin saves only 0.04 ms and visibly flattens the undersides (gallery 1260).

- 2026-12-12: clouds-0016, cloud shadows on the ground (claude-agent-clouds15; ADR 0037 accepted).
  - **What.** `clouds.shadow` publishes `clouds.sun_transmittance`, and lighting-gi multiplies `light.sun_vis` by it. Every surface that applies `light.sun_vis` now gets cloud shadows: terrain, stands, grass, snow, water.
  - **How it runs.**
    - Raster passes, because R16Float is not a storage format.
    - Once per build: a layer-range grid (8 x 8 texel cells, 6 probe heights per layer plus the range ends).
    - Every frame: one slice of rows, marched in 12 shares per texel (3 layers x 4 interleaved shares, `R32Float` scratch), then summed into the back texture.
    - The finished build is copied to the published texture one frame later, together with its mapping.
    - Build length: 64 frames with the sun above 20 deg, 256 below. With no map yet (start, teleport) it runs 16 slices per frame, so the first map appears after 4 frames (high sun) or 16 (low sun).
  - **Why so split.** The pass is latency-bound, not throughput-bound. With one fragment per texel, 32 rows took 0.22 ms and 16 rows 0.17 ms: the longest chain of dependent fetches in one fragment sets the time.
  - **Cost (L40S, owner view, `clouds.shadow` p50 / p99).**
    - 21:00 UTC: 0.067 / 0.098 ms.
    - 02:15 UTC (sun 7 deg): 0.073 / 0.091 ms.
    - Before the split and the range grid: 0.28 / 0.32 ms and 0.53 / 0.94 ms.
  - **Accuracy (`clouds_bench shadow`, 400 random ground points within 40 km).** The CPU reference marches the CPU density along the sun from each point in 20 m steps. The GPU value is read through the published mapping exactly as `sun_vis.slang` reads it.
    - Sun at 64 deg: shadowed or not agrees on 99.5% of points. Texel-centre error p95 0.021, 5.5% of points over 0.02.
    - Sun at 7 deg: 98% agree. Texel-centre p95 0.07, max 0.26, 12% over 0.02. This is step aliasing on 25 km slant paths; 200 steps per layer would bring it to 9%.
  - **Fixed on the way.** Layer ranges taken from a single column missed clouds whose layer the line crosses 40 to 80 km away at low sun (errors of 1.0). Probing 6 heights per layer fixed that.
  - **Measured, not kept.** Contiguous step blocks with a 4 km column refetch: slower and less accurate. 300 m steps at high sun: 0.068 ms but 8.5% of points over 0.02.
  - **Owner view (gallery 1480, 1481, 1482).** At 15:00 the camera stands inside a cumulus shadow. At golden hour, cloud shadows cross the Wasatch face.
    - The first report of 3.4% for shaded over sunlit was a measurement error: it inverted the sRGB curve on a DoRF-encoded still.
    - With fixed exposure and the DoRF curve inverted, the clear-sky fill gives 9.9% (R 6.9%, G 9.7%, B 16.2%). That equals the engine's own fill, e_sky 15.5 over 150 global (green).
    - `light.sun_vis` multiplies only the sun term; the sky term was never attenuated. The gap was the missing light scattered by the clouds themselves.
  - **Edge width (10 to 90%).**
    - 15:00: median 9 px (4 to 18) on the range at 15 to 25 km. The physical penumbra there is about 20 m, under 2 px; the 94 m texel gives about 6 px. The near cascade is the fix.
    - Golden hour: median 31 px. The physical penumbra (about 230 m at 25 km of slant path) is wider than the texel there.
  - **Cloudy sky fill (`clouds.sky`, `CloudState::sky_ratio`).**
    - Every 4 frames, 256 cosine-weighted hemisphere rays from the camera run the view's `march_seg`, each ray in 8 pieces on separate threads.
    - Ratio = sum of (cloud radiance + clear sky through the cloud) over sum of clear sky, in the same quadrature, per channel.
    - It is smoothed over 3 s of frame time and dropped on a history reset. The engine multiplies `e_sky` by it, so every consumer's `sky_w` gets it; the sun term alone carries the shadow. `STW_NO_CLOUD_SKY` turns it off for A/B.
    - Source: under broken cumulus, instantaneous diffuse exceeds clear sky by up to 225 W m^-2 (Berg, Kassianov, Long and Mills 2011, JGR 116 D01202, eight ARM SGP summers).
    - 15:00: sky ratio 1.39. Shaded over sunlit goes from 9.9% to 13.8% (R 11.1%, G 13.6%, B 19.5%), inside the sourced 10 to 20%.
    - Golden hour: sky ratio 1.71. The shaded foreground is 31% brighter.
    - It still looks dark at fixed exposure because the DoRF response has no toe (14% of the signal encodes to about 20/255). That belongs to camera-optics.
    - Cost: 0.31 ms p99 on update frames (1 in 4), about 0.001 ms p50. The first version, one full march per thread, took 0.83 ms.
    - Measured, not kept:
      - A 0.16 rad footprint (each direction's cone) costs 0.06 ms but smears cumulus into a bright haze (ratio 4.6).
      - Capping sun samples at 1 or 2 biases the ratio to 3.0 and 1.9.
      - 16 pieces: 0.28 ms. Each piece that starts inside a cloud pays a surface bisection.
    - Limits: one ratio for all of the view, and no directional shape. Step two is clouds-0022.
    - The 0.31 ms spike is the next cost target: resume the march across frames with persistent ray state, so each frame's chain stays short.
  - **`CloudState::set_field`** swaps the field (a new snapshot, for example a date change) without rebuilding the passes. It bumps `field_gen`, which keys every cached bind group over the field (`bind_key`), and resets like a history reset: temporal history, planner (re-bake), shadow map (catch-up), sky ratio.
    - Fixed on the way: `clouds.shadow` checked `frame.reset`, which `clouds.bake` had already cleared, so a teleport never triggered the catch-up. It now checks `frames <= 1`.
- **2026-12-12 clouds-0021 (claude-agent-orbitclouds): orbit clouds, step 1.** Research note `docs/research/clouds-orbit-to-ground.md`; ADR 0041 (Accepted: coarse coverage octaves, orographic and optional observed conditioning).
  - **Scorecard** `tools/orbit/`: nadir stack (`make_path.py`, `stack.sh`, about 2 min on the pod per variant), `score.py` (engine and reference box-averaged onto one tangent-plane grid at the spot, never finer than 1.5 reference pixels), `table.py`, `fetch_refs.sh` (GIBS MODIS Terra for a day, GOES-West ABI for an instant; `$STW_DATA/refs/clouds/orbit`, evaluation only). Self-test (synthetic stills sampled from GOES): per-view block r 0.98 to 0.999, cross-scale bias 0.000 to 0.002.
  - **Dive-date snapshot.** `era5-2026-10-01T22` and `T23` built with the existing pipeline (ARCO-ERA5 has the date), calibrated on the desktop CPU in 13 min (4 threads; cache `-fba68db6dccee5f7`). Over the Dive box ERA5 at T22 and GOES-West at 22:30 agree on the large structure (cirrus NW, cloud over Colorado, clear Great Basin); ERA5 misses the Wasatch cumulus. `build_snapshot.py` wrote "2012" into every attribution; now the data year.
  - **Diagnosis.** (1) Coarse coverage was a diluted medium (p x in-cloud extinction): a half-cloudy pixel became an opaque grey slab. (2) From above, clouds were about 10x too dark: octaves give about 0.004 /sr at 150 deg scattering, a tau-10 cloud reflects about 0.5 (R mu0 / pi). The clouds were darker than the desert (gallery 2150 top row).
  - **Change** (`march.slang`, `pass.rs` settings `ica`, `slab_near`, frame field `orbit`): independent-column compositing on coarse samples (p and the in-cloud extinction from the column the march holds), and the slab source (single scattering plus the delta-Eddington reflectance or diffuse transmittance of the column's optical depth, for the face seen) at every footprint without `thick_light`. Valley View keeps its own term.
  - **Results** (table in Metrics, arms in `experiments.jsonl`): orbit to 60 km clouds are white with ground between them; contrast and veil move most of the way to MODIS; block r with MODIS from negative to 0.34 to 0.59. Sunset Dive frames 1200 and 1400: the bright stair-step rims of clouds-0014 are mostly gone (gallery 2151), because they were thin partial-cover edges lit at grazing sun; the deck near the terminator is now dim and not yet checked against GOES at 01:00. Owner view: A vs main path mean 0.84/255, max 8, 0.003% of pixels over 2; main path vs itself 1.62/255, max 8, 0.007% (noise level). Cost: Dive frames 600 to 3000, L40S exclusive at 2,505 MHz, clouds p50 0.513 -> 0.520 ms, p99 1.192 -> 1.196 ms.
  - **Rejected / diagnostic.** `thick=1` at orbit is darker, not brighter (Nubis density probability is tiny at coarse density). The square at 300 km over Colorado and the blurry eastern Uintas are terrain outside the Dive data region (present with clouds off), not clouds-0014; the scorecard spot moved to the Dive target.
  - **Still wrong.** No organisation between 28 and 8 km (uniform 8 km blobs where MODIS has ridge-aligned cumulus): ADR 0041. Soft blob edges at 60 and 10 km. The 60 vs 10 km cross-scale term is unreliable (49 cells, parallax of clouds at 6 km projected at 4 km). The scorecard's red channel still sees the engine's haze; MODIS true colour is Rayleigh-corrected.


### 2026-12-12, clouds-0025, Olympus west evaluation

Fine cumulus bases lift between lobes using the existing filtered 3D billow field. Keep lift below 42% of the dome and measure water growth above the local base. Trial 28 also projects incident solar flux by the cosine of the zenith angle near the base. The height blend is a hypothesis. Review still required outside this weather regime.

June 25 21 UTC snapshot, June 26 00:15 UTC sun, Valley View profile, STW_CLOUDS_SETTINGS=thick=1,sun=7,vbase=0.38,diffk=0.18. Run tools/cloud_edges.py on the oblique reference directory and six-shot directories. On the 854 px sky bands the longest nearly horizontal edge averaged 272.5 px before, 155.5 px after and 160 px in the preview. This is sensitive to brightness and the window boundary. Top strip luma SD 43.8 to 29.5 vs 14.5 target. West flight intermediate mountain MAE 29.458 to 29.548, slightly worse. No promotion.

### 2026-12-12, clouds-0026, fly through the independent-column transition

On the Olympus orbit descent, cloud tops went dim as the footprint fell through 500 m. The march was turning off its multiple-scattering slab source at the same time it resolved fractional column coverage. Keep the top source until the cloud skin is resolved, fading over 16 to 256 m of footprint in log space. The angular gate leaves views looking up unchanged. Density and geographic placement are unchanged. Taper the outer 12 km of the direct shadow atlas into its clear border. Refresh the atlas in 80 ms of playback time during accelerated sunrise (4 slices at 50 fps, 8 at 100 fps).

At 720p50 with the cinematic response, image p95 at 13.5 s rose from 126 to 188. The largest fraction changing by more than 25 grey levels after motion compensation at 18 to 22 s fell from 2.75% to 0.53%. Measured with OpenCV Farneback on 320 by 180 luma, cropping 8 pixels from each edge. This is a temporal diagnostic only. The dark blue cast under passing clouds is still visible in the final 1080p50 recording. All 25 cloud tests passed on L40S.

### 2026-12-12, clouds-0026, orbit handover

During the Olympus dawn flight, screen coverage resolved before the cloud-top light transport did. Keeping slab lighting as a function of physical footprint through that interval raised frame p95 luma at 13.5 s from 126 to 188. Tapering opacity over the outer 12 km of the shadow atlas avoids a visible square edge. The atlas now snaps around a 16 km local ECEF anchor so solar rotation moves its sampling lattice about a nearby point. The transition through an anchor boundary can still shift the sample phase.

Evaluation uses the live Olympus path at 720p50 and a 320 by 180 luminance proxy with dense backward optical flow and an 8 px crop. At 18 to 22 s, comparing v19 with v22, the mean absolute residual difference between atlas publication frames and the other frames fell from 0.81 to 0.27 levels. From 22 to 23.5 s, the peak publication-frame fraction changing by more than 25 levels fell from 0.291 to 0.177 percent. These are self-consistency checks. Optical flow does not measure accuracy against a real cloud field.

### 2026-12-13 clouds-0027, winter storm base

For a controlled A/B, run `apps/stw` with `--clouds --clouds-profile valley-view --clouds-snapshot winter-overcast --clock-rate 1`, then substitute `winter-broken`. The two synthetic soundings supply cover, altitude, condensate path, ice fraction and winds. Their horizontally uniform meteorology bypasses the ERA5 calibration cache. The engine still generates local cloud structure, movement and optical effects from its seeded field. These are illustrative conditions, not hindcasts or local snow rates.

* [WMO nimbostratus](https://cloudatlas.wmo.int/en/explanatory-remarks-nimbostratus.html) describes gaps within a diffuse, sun-obscuring deck and turbulent fragments beneath it. [A Utah winter mountain study](https://journals.ametsoc.org/view/journals/atsc/47/11/1520-0469_1990_047_1323_ioawms_2_0_co_2.xml) and [IPEX](https://ams.confex.com/ams/10Mountain/techprogram/paper_40673.htm) motivate varying ice and liquid proportions. [Alta storm images](https://www.fox13now.com/weather/alta-receives-over-2-feet-of-snow-passes-monthly-average) and [a second Alta scene](https://snowbrains.com/wp-content/uploads/2017/01/IMG_3069-min.jpg) show contrast falling away on upper slopes. These guided visual checks only.
* A ray stopping at 1% transmission still showed the solar disc through deep cloud. The termination threshold now tightens continuously near the sun. In the fixed Sundial shot, peak 8-bit luma near the disc went from 255 to 189, then to 178 with the mixed-phase change. The sun remains visible through thin patches.
* Low and mid layers on the fine path now shift from the liquid cumulus model toward sheared decks as ice fraction rises from 8% to 32%. The existing erosion field moves both margins, modulates extinction and breaks up coverage edges. The profile has nominal integral 0.7 before local modulation. It uses the column water path, without a claim of exact mass conservation after erosion. The added detail fades from 125 to 250 m footprint. No camera-relative placement or scene-specific coordinates in the model.
* Fixed 1280x720 peak views in `gallery/2026-12-13/wintercloud/` use `--stand 40.606100,-111.692645,148,16 --eye 15 --fov 70 --utc 2013-02-01T17:40 --snow` with `STW_CLOUDS_SETTINGS=thick=1,sun=7,vbase=0.38,diffk=0.18`. Top 200 rows of overcast sky changed from luma SD 2.4 to 8.3. In broken cover the largest horizontal single-pixel step in those rows dropped from 10 to 6. The gap still looks soft, especially at distance. The accelerated clip holds the camera while weather advances at 15x. Across 300 frame pairs, mean absolute luma change per pair in the top 220 rows had median 0.32/255 and p99 0.70. Peak 1.59 coincided with the second video keyframe. First to last was 14.76.
* L40S release tests passed, 27 tests. Across 1.6 million existing synthetic and ERA5 CPU/GPU probes, worst error was 0.600% of peak extinction. At 4900 m in the added 24 by 24 grid, 575 of 576 cloudy overcast samples and 429 of 430 cloudy broken samples changed by more than 0.00001 per metre over 20 s. Replaying time zero matched exactly. Both detail transition boundaries passed the continuity check.
* Exclusive L40S, off desktop, 1920x1080, 9 s per fixed Sundial view, direct 128 steps and seven solar taps. At P0 2520 MHz the overcast and broken cases averaged 63.39 and 64.42 fps respectively, frame p99 19.00 and 19.00 ms, GPU p99 13.74 and 11.96 ms, clouds group p99 9.03 and 7.26 ms. This clears 30 fps on that scene but exceeds layer and total budgets. Cold GPU maxima of 150 and 168 ms include startup. A trial with the clipmap and 40 steps, four solar taps, blew out the overcast deck around the sun and changed gap placement. Rejected that configuration. These cost tests exclude concurrent new precipitation work.
* The isolated `bench quick --layer clouds --clouds` retry, run `2026-12-13T16:17:00Z-nogit-quick-engine-252967`, repeated poses, leaves and draws on all three paths but failed clock validation. All 62 P0 samples were below 2500 MHz. The reference-machine gate remains open.
* In a direct-density test with 48 far steps, four solar samples reproduced the washout even without the clipmap. Restoring seven solar samples at the same 48 steps brought the highlight back to 178. This matched the 128-step overcast sky to a mean absolute luma difference of 0.12/255 across the top 200 rows. At the minimum 30 m starting interval, doubling steps reach only 450 m with four samples versus 3810 m with seven. Keep the quality settings pending a broader motion test.

2026-12-13, water-lakes-0018. Proposed [ADR 0055](../../docs/decisions/0055-water-sky.md).
CloudState::sky_directions exposes 16 cosine rings by 16 east-to-north
azimuths. Each entry holds cloud radiance RGB and transmittance from the
existing sky readback. The grid clears with sky history. The lake can also
read clouds.radiance after reconstruction for detailed visible directions.

2026-12-13. ADR 0057 trial for synthetic storm playback. The GPU field
uses parameter word 28 to scale both cover bands and water path. The app
matches this in its lighting column and disables cached density for the
moving deck. Default scale 1 retains the ordinary snapshot. See
layers/weather/README.md for the local-shadow tradeoff.

### 2026-12-13 Wasatch formation and accelerated shadows

[Research and repro](../../docs/research/wasatch-upslope.md). The synthetic
wasatch-upslope case requires the derived N40 W112 flow surface. Keep
clip=0. Its GPU terrain conditioning is specific to this experiment.
Grove-33 tests the general top lighting change separately on ERA5.

The general shadow pass switches above 0.25 simulated seconds per frame to
a 256-square march every frame and returns at 0.10 or below. The 1024-square
published texture still covers 96 km. Interpolate transmittance after the
march. Keep the normal sliced path at ordinary speed. The trade is softer
shadow edges and a larger minimum scratch allocation (3 MiB instead of
0.75 MiB at default slices). The previously completed map is still published
one frame later. Compare clips with tools/upslope/shadow_steps.py.

| Lower-frame measurement at 60x | Valley 37 to 40 | Crest 38 to 41 |
| --- | --- | --- |
| Change at old update frames divided by neighboring change | 3.350 to 0.801 | 1.535 to 0.901 |
| Peak absolute mean luma change, 8-bit | 1.076 to 0.510 | 3.656 to 1.537 |

This measures periodic stepping in the encoded video. It includes moving
clouds. It is not a reference shadow accuracy test.

### East approach study, 2026-12-13

The [winter walk](../weather/README.md) uses the synthetic wasatch-east
snapshot. Its regional curtain, shelf and ice shield move west at a
prescribed front speed of 13 m/s with differential internal advection.
The GPU density and terrain shadow use the same boundary. The sun
estimate for the powder uses the layer midpoint projection and ignores
small folds. Use clip=0. See [ADR 0058](../../docs/decisions/0058-winter-front.md).

### 2026-12-13. Winter skyline

A terrain-clipped ray used in the 3 by 3 history clamp admitted clear
sky above a cloud-backed crest. Reject it for sky rays. If all four
half-resolution taps hit terrain, search one extra ring for sky.
At frame 30 of grove-53 and 55, the median local blue excess over the
crest fell from 17 to 0 code values. The sample is 310 columns from
x 790, at the original maximum B minus R in rows 255 through 364,
relative to 14 pixels higher. This is one matched 1080p view.

### 2026-12-13 | Backlit boundaries

Trial sky-08 includes local density in the first light-path interval
near forward scattering. This limits light leaking through a thin skin
when the first midpoint is clear. The ambient estimate returns diffuse
sky via ground albedo and exposes a larger fraction of the hemisphere
on thin sun paths. See sky-11 for a 32 degree view through broken clouds.
The steady rim frame changed only slightly, upper-band mean 55.74 to
55.89. The larger change during twilight comes from overlapping sources.

L40S 1080p, the 12 second 480x valley dusk replay, GPU lock and
2520 MHz after warmup. Run 10 averaged 58.52 FPS with GPU p99
13.78 ms. Run 12 with STW_CLOUDS_SETTINGS=far=72,interleave=4
averaged 77.72 FPS with GPU p99 10.77 ms. Both exceeded 10 ms.
Kept the regular profile. In a 960 by 460 sky crop the 95th percentile
of mean absolute temporal second differences grew from 3.90 to 4.15
in encoded luma units. This includes motion and encoder noise.

### 2026-12-13, valley-view-0022

CloudParams v3 changes the mixed-phase profile in the fine path. Wind-sheared coverage excess sets the broad cap. The filtered billow field perturbs it within the sounding, and the layer gain compensates for shortening the profile. A 210 m optical path estimates scattering probability for mixed-phase crests. This is a rendering approximation. The upper ice sheet is separate.

The winter regression samples the middle layer alone in 576 columns with 60 heights each. The P90 to P10 height spread was 1296 m at the 0.001/m extinction threshold. Mean column optical depth was 93.7% of the sounding target. CPU/GPU comparison passed at 30,000 points per case. See ADR 0066 and the flight log in apps/stw. The first pass raised spatial standard deviation from 2.46 to 25.03 gray levels between flights 19 and 22, averaging frames 30 to 149 over x 60 to 259 and y 88 to 153 at 320x180. This measures visible structure only. Review flight 25 for the subsequent cap adjustment.

### 2026-12-13, wind shear within a mixed-phase deck

The earlier 90 s tilt displaced the middle deck with height but translated its entire shape rigidly. In density v4, use the low and middle wind difference divided by layer centre spacing. Scale by each layer depth, capped at the full difference where layers overlap. Empty or inverted intervals give no differential motion. Sample the erosion field at the inferred quarter-height velocity and the crown field at three-quarter height. The coverage field retains its central wind and finite tilt. Keeping a single velocity per detail field avoids stretching individual noise octaves indefinitely.

This is a two-speed approximation. The fields both affect extinction and can overlap vertically. It does not solve storm dynamics. For the wasatch-east shelf, the prescribed eastward speeds in m/s are -13.5 at the base, -14 at the centre and -14.5 at the crown. Check stills 120 simulation seconds apart for 120 m of relative displacement. No extra noise fetches. See `tests/shear.rs` for the isolated stationary low deck test.

### 2026-12-13, mixed-phase cloud bases and phase through distance (clouds-0030)

[WMO on Nimbostratus](https://cloudatlas.wmo.int/en/explanatory-remarks-nimbostratus.html) describes turbulent fragments in moist air below the deck. As a visual approximation, lower the condensation level where filtered billows and coverage excess are high. Keep the ramps apart and divide by the full profile integral. Its minimum is 0.1175, half the sum of the ramp widths. A 0.30 floor lost water in thin portions. Keep the mixed-phase type independent of the detail fade. Otherwise the broken deck becomes liquid cumulus near a 250 m footprint.

The winter regression checks 576 columns times 60 heights of the middle deck, before the regional front mask. The first and last 0.001/m crossings define the base and top at a 20 m footprint. Ratios are integrated extinction divided by the sounding target. Across the six footprints the largest absolute ice fraction error stayed below 0.000001. The earlier broken profile reached 0.620 error and 3.840 times the target at 250 m.

| Sounding | Base P90-P10 m | Top P90-P10 m | 20 m | 125 m | 187.5 m | 250 m | 500 m | 4000 m |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| wasatch-east | 448 | 1296 | .993 | .989 | .989 | .991 | .989 | 1.000 |
| winter-broken | 312 | 623 | 1.026 | 1.026 | 1.031 | 1.030 | 1.016 | 1.000 |

Original east base spread was 199 m. Initial geometry alone changed little at range. In rows 315 through 431 of the 1600 by 900 live stills, mean absolute gray change was 0.454 of 255 for 143 to 145 and 0.447 for 144 to 146. Inspect a nearer transect before judging visual relief. These numbers precede the integral correction. The combined L40S parity run passed 30,000 points per case, with maximum absolute CPU/GPU extinction difference at most 0.301% of each case's peak. Reference Dive timing is pending.

### 2026-12-13, regional east front

The local sounding previously extended to a longitude discontinuity at the date line. [ADR 0070](../../docs/decisions/0070-regional-front.md) uses one distance weight per 0.25 degree node. Full local cover occupies 35 nodes. Another 387 taper to the background, leaving 1,037,818 nodes unchanged. These counts refer to the grid, not area. In the transition, blend mean water and ice mass before dividing by cover. The visible and shadow passes use the same function and weight in slice 7.w. CPU particle sunlight samples the same mask without local folds. The nominal radii of 80 and 280 km apply at nodes. Between them the hardware interpolates. The standalone wasatch-east sounding is clear outside its region. Use overlay_east_front on a calibrated background for global coverage.

### 2026-12-13, clouds-0031, orbital descent and ice sheets

The thick profile used two pixel footprints as its first cloud surface step. At orbital distances this could span several layers. The march now refines only when finer than its primary interval, stops refinement at that boundary and fades the additional sun samples by their stride. A fractional last step keeps earlier samples in place as the count changes. In a scalar 12 km shell test at 48 degree vertical FOV and 720p, changing the desired count from 7.99999 to 8.00001 shifted existing jitter-free midpoints by up to 1259.55 m before and 0.0284 m after, relative to shell entry. This tests sampling geometry only.

Above the middle deck the 1 km detail octave no longer controls the large-scale shear. The ice sheet's former fixed 500 m denominator over-weighted deep cores and lost water at thin edges. Normalize by the support minus one ramp width and sample three filtered erosion bands on a common plane displaced by shear. The isolated 2 km layer in `tests/shear.rs` produced these mean vertical optical depths over a 144 by 144 grid.

| Footprint and model | Calm | East shear | North shear |
|---|---:|---:|---:|
| 60 m, fixed path | 0.239 | 0.255 | 0.238 |
| 60 m, integrated path | 0.537 | 0.556 | 0.533 |
| 600 m, either | 0.528 | 0.533 | 0.521 |

See the [storm and descent study](../../docs/research/wasatch-storm-descent.md). The L40S parity test passed 30,000 points per case. Still frames cannot establish absence of transient aliasing. Check oblique views through the ice and count transitions during descent. Reference desktop timing is pending.

### 2026-12-13, clouds-0033, precipitation under the moving shelf

The front's lowest layer samples the advecting middle shelf and its wind shear. The stronger cores continue below the weaker streamers. View and shadow marches evaluate the same fall path. The western edge must clip only the part of the column supplied by this storm. Weighting the edge by distance alone created a ring over otherwise clear ground, visible in [160](../../gallery/2026-12-13/orbit-160-shot-01030.jpg). Compare [170](../../gallery/2026-12-13/orbit-170-shot-01030.jpg). The test in winter.rs checks a clear background west of the front. The CPU solar estimate still omits the procedural folds and bends.

See [the still comparisons and costs](../../docs/research/wasatch-storm-descent.md). The cloud shader uses an approximate fall velocity. The shaft shape does not predict surface rainfall.

At high ice, the shortest light step now reuses the local extinction and blends to the midpoint from 30 to 60 m. Comparing runs 190 and 193 at 14 matched poses, the worst mean luma change was 0.151/255. The 9 to 12 km median cloud time went from 14.63 to 13.79 ms on L40S with variable clocks. Treat that as diagnostic. Compare [broken](../../gallery/2026-12-13/storm-198.jpg), [overcast](../../gallery/2026-12-13/storm-199.jpg) and [evening](../../gallery/2026-12-13/storm-200.jpg). Overcast still loses relief.

2026-12-13, clouds-0035/36. The Wasatch shelf has wind-driven flanks. The proposed front_rain_edge observer query follows its leading folds at the cloud frame time. See ADR 0077 and docs/research/wasatch-storm-descent.md. L40S west walk 327 at 1080p measured clouds median 5.54 ms and p99 7.94 ms. Reference gate outstanding.
- 2026-12-14, valley-view-0033, [proposed ADR 0081 and metrics](../../docs/decisions/0081-millcreek-distance.md). High sheets in the fine-shape profile now use full billow displacement plus signed erosion at 800, 400 and 200 m. Those transforms already run in the billow loop. Use twice the variation about one and clip negative density. Sky mean moved from 120.86 to 120.73. Retest against other days and viewing angles before accepting the change.
- 2026-12-25, shade-truth (swarm). Is ground under broken cumulus lit too weakly for the sky we draw?
  - **Sky to ground is right.** `bench/dome.sh` renders the whole dome from a stand and integrates it (`bench/dome.py`). Owner stand, 21:00 UTC, green: drawn sky 28.7 to 29.3 W/m2, `e_sky` 29.3. Nothing is occluded twice, and the cloud shadow is not applied to sky light.
  - **The clouds themselves were too dark from below.** `examples/sky_truth.rs` bakes the CPU density of the drawn field and path traces it on the CPU (all orders, ground bounce, about 5 s). It matches DISORT's diffuse transmittance at tau 1, 4, 16 and 64 to its noise (0.01). True sky light there: 43 W/m2. Opaque cloud was 1.6 to 2.1 times too dark at every hour tried (18:00, 21:00, 00:30, 01:45 UTC). Of the 35 W/m2/sr such cloud should show at 21:00, 30 is sunlight diffused through it, 2.6 sky and 2.7 light off the ground.
  - **Causes, both in `cl_light`.** (1) The diffused sunlight was weighed by droplet density against a dense cumulus (sigma / 0.08 per metre), so ice and mixed cloud, ten times thinner per metre and just as opaque, got a quarter of it. (2) The ambient term failed the white furnace: a cloud between equal light from above and below must vanish, and came out at 0.25 to 0.38 of it.
  - **Fix** (`shaders/cloud_inner_light.slang`, test `tests/inner_light.rs`): the chance of scattering again within 250 m, and the mean of the light from both sides. The 250 m is the one fitted number: 500 m gives 0.95 to 1.18 of the truth, 250 m 0.91 to 1.11. View and `clouds.sky` share the function, so sky and ground move together.
  - **Against measurements,** shade over sunlit level ground: path traced 0.25 to 0.31, engine before 0.17. He et al. 2024 (ACP 24, 11391, table 2) 0.27; Boulder minute data in visible light 0.27 [0.18, 0.36] (lane scout-lightratio); Mol et al. 2023 (arXiv 2307.06980) about 0.3.
  - **Live GPU after the fix,** settled `e_sky` before, after, traced (W/m2 green, 400 warm frames): 21:00 29.0, 41.9, 42.0; 00:30 19.9, 34.6, 34.5; 18:00 24.9 (60 frames), 35.8, 33.5; 01:45 (sun 12 deg, 200 frames) 11.3, 18.5, 15.8. So low sun is now 17% too bright, after 28% too dark. Use at least 200 warm frames: after 60 the new values still read up to 10% low. Median opaque cloud from below at 21:00 (60 frames): 14.7, 25.0, 26.6.
  - **Price:** at the owner pose the default tone curve clips more of the brighter clouds (pure white in the top 30% of the picture: 2.7 to 7.2%; in the box of the large cloud 14 to 28%), and its grey base is paler on screen. The raw spread over opaque cloud is close to the traced one (10th to 90th percentile 18.7 to 41.8 against 20.0 to 47.9), so this belongs to the tone curve.
  - **Limits.** Clear sky in the reference is uniform and there is no air between the clouds. Opaque cloud is 5 to 10% too dark at high sun and 8% too bright at 01:45 (medians), and flatter than traced at low sun (the sun march sees 450 m of cloud, and a slab of the same depth transmits more). The front profile keeps its 120 m parcel. One ratio still serves the whole view.

### 2026-12-24, swarm night, cellular cumulus (ADR 0098, proposed)

[ADR 0098](../../docs/decisions/0098-cumulus-puffs.md) holds the decision; every attempt is in `experiments.jsonl` (task `swarm-clouds`). What the next agent should know:

- The old billows had their creases outward. Cauliflower needs round bulges, so the detail now comes from a cellular volume (`noise.rs puff_volume`, binding 37).
- The first distance-to-dome estimate used only the tangent plane at the sample's height. Near the cap that plane is almost level, so points 640 m outside a cloud read as 30 m from its surface. The result was slabs beside clouds, cut straight at the coverage bound. The smallest of three tangent planes fixes it.
- Cumulus of the `-blcu` snapshots had been cut flat at 800 m depth, whatever the cloud's width.
- An hour without a `-blcu` snapshot fell back to the raw 18 UTC day, a grey stratiform deck. The app now takes the latest of the 4 hours before. The calibrations for 20, 22 and 23 UTC are cached under `$STW_DATA/derived/clouds/calibration`; an uncached hour solves for minutes on first use.
- Ridge forcing needs `$STW_DATA/derived/clouds/orography.f16` (`pipeline/clouds/orography.py`). Without it the field is unchanged.
- Review poses: `tools/photo/views.sh`. Their p50 values on the shared L40S jump by tens of ms; use `tools/photo/ab_cost.sh`, which alternates two binaries, for indicative cost.
- Not done: the orbit scorecard with the ridge term, the RTX 4070 SUPER timing, and ghosting of the full-resolution history in fast flight.
- Low sun: the march has no surface normal, so a sun 12 degrees up lit every side fully and the clouds clipped. Shrinking the diffuse term as the sun path grows (`low_sun` in `march.slang`) shades them. Critic: better than before, but the old stratiform deck still wins that view.
- Six attempts to remove the lone lumps by eroding or capping the outline (p16 to p21) all lost: the caps leave smooth slab sides or lattice scraps. The lumps are small cells of the coverage field, so remove them there, not in the surface distance. The small white fragments were a separate fault: puffs outside the outline still pushed outward at 35%. Fading that push to zero between 200 m inside and 120 m outside removes them and keeps the flanks (p23).
- Lone lumps, solved in the coverage field (q2): `cumulus_excess` lets the 2 and 1 km octaves cut into a cloud freely but add to it only near the 8 + 4 km field's own edge. `inv_cdf_cu` holds the quantiles of the threshold of that gated field, so mean cover is that of the snapshot. Where the coarse field barely makes a cloud, the dome is low (`CU_S0_SMALL_M`).
- Fine horizontal lines on lit flanks, solved (q4): they were contours of equal distance. The march jittered the sample inside each step, but not the step boundaries, and the lit skin of a cloud ends at the next boundary. The jitter now shifts the whole grid. Exact filter weights (q3) changed nothing.
- Cirrus kept one mean depth at every distance (q6): only the near sheet was thinned (`CIRRUS_TAU`), so the far one carried the full water path, 8 times more at cover 0.35 and up to 50 times for small thick covers. The far sheet now carries the near mean, `CIRRUS_MEAN` a + b sqrt(cover) of the thinned path (`examples/cirrus_probe.rs`: 0.98 to 1.035 over cover 0.03 to 0.9, footprints 60 m to 2 km). Consequence: broken high cloud holds less ice than the ERA5 path says, near and far. The Dive profile (no fine shapes) is unchanged: full path at every distance. `ice_structure_follows_vertical_shear` tests cover 0.35 again.
- White cloud tops were the display, not the light: the default curve clipped 2.7 stops over the meter, at 0.29 of a sunlit white card at owner, where the clouds reach 0.70. The highlight shoulder (camera-optics-0020) cures it.
- `swarm/clouds-exposure` joins four things in this order: the audit of the march, these clouds, the light of shade-truth, the shoulder. It has one version of the light: shade-truth's amounts, with the sunlit flanks, the low sun slant and the openness of this lane on the diffused sunlight only. Never on the ambient light: that breaks the white room rule of `tests/inner_light.rs`. Not built when this was written.
- One exposure cannot give grey undersides and readable grass in cloud shade together (`tools/photo/display_replay.py`: half a stop down takes owner clouds from 239 to 229 and its grass from 52 to 37). Reducing large scale contrast to 0.75 moved both the right way in the replay. Views for the next test: `tools/photo/exposure_views.sh`.

### 2026-12-24, motion lane: cloud shadows dissolve between sun maps

A finished sun map used to replace the published one in a single frame, so every 64 frames (256 at low sun) the shade in view jumped by one build of camera and wind travel. `clouds.shadow` now keeps the previous and the new map and publishes a blend whose weight goes from 0 to 1 over the length of the next build. The previous map is moved into the new placement first (`remap`: whole texels when only the camera moved, matched at the camera's height when the sun turned). `CloudState::sun_map` still changes at the publish frame and always describes the published texture. The first map, a teleport and accelerated weather publish at once, as before.

Matched run, `bench/motion` `approach` (Olympus path frames 3000 to 3698, five publishes, RTX 4090, shared GPU): publishes where at least 12 tiles of 40 px step at once went from 3 (36, 21 and 17 tiles) to 0, pop spike tiles from 32 to 18, and shimmer and popping in every distance band were equal or slightly lower. The blind critic chose the new version ([before and after](../../gallery/2026-12-25/motion-01-cloud-shadow-dissolve.jpg)).

Low sun (same flight at 2012-06-26T01:45, one publish, merged base): the publish frame stepped 26.3 luma levels in its worst 120 px block, 10 times the frames around it, with 88 tiles stepping at once. With the dissolve it steps 2.6 levels, like its neighbours ([before and after](../../gallery/2026-12-25/motion-02-cloud-shadow-low-sun.jpg)).

Limits: shadows trail the clouds by up to one more build. No double shadow edge was visible halfway through a dissolve at high sun, or 35% through one at low sun (the clip ends there; the middle of a low-sun dissolve was not seen). GPU cost (one 1024 x 1024 pass over two textures per frame, plus two copies per publish, and 4 MiB) is not measured.
