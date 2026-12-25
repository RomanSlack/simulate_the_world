# Layer: Snow and ice (`snow-ice`)

**Maturity:** M1 (Specced), with a first measured cover in `apps/stw --snow` (path to M2; over its proposed budget, see Budgets)
**Bands:** B0-B5
**Depends on:** `core-coords` (world date, `SimTime`; ADR 0020 proposed), `procgen-core` (seeds, `gnoise3`, ADR 0009), `render-core` (`vis.depth`), `pipeline/snow` (measured fields), `ecology` (canopy gap fraction; placeholder table today), `terrain` (heights, slope; through `vis.depth` and `terrain.normal`), `materials` (surface detail and BRDF, ADR 0018, not yet)
**Depended on by:** `ecology` (land composite `s_vis`), `atmosphere` (regional ground albedo, ADR 0016), `terrain` / material resolve (snow over the land albedo), later `trees-conifer` (snow on branches), `water-lakes` (lake ice), `lighting-gi`

## Purpose

`snow-ice` owns snow on the ground and on objects, and later glacier and lake ice: where it lies, how deep, how old, and what it looks like, **for the world date** (ADR 0020). Measured snow (cover, depth, age) comes in at data resolution (1 km SNODAS in the US, 4 km IMS for the Northern Hemisphere); below that, procedural redistribution keeps the measured mean (rule 4).

Not responsible for: falling snow in the air (`weather`, later), the snow-free land underneath (`terrain` albedo pages, `ecology`), shading models in general (`materials`; this layer publishes what snow needs from it), sea ice (`ocean`).

## What reality looks like

**Optics.**
- Pure fresh snow: spectral albedo above 0.98 from 400 to 600 nm, about 0.97 at 650 nm, falling steeply in the near-infrared (about 0.8 at 1.0 um, under 0.1 at 1.5 and 2.0 um; grain radius 50 to 100 um) (Wiscombe and Warren 1980, J. Atmos. Sci. 37). Visible albedo barely depends on grain size; the near-infrared drop grows with grain size, so ageing shows mostly outside the visible.
- Impurities lower the visible albedo, blue first: tens of ppb of soot take 0.01 to 0.05 off at 400 to 500 nm (Warren and Wiscombe 1980). Mid-latitude new snow, visible broadband: 0.90 to 0.95; old snow 0.7 to 0.8 (Warren 1982, Rev. Geophys. 20; Oke 1987 table 1.1 gives fresh snow 0.75 to 0.95 shortwave). Spring dust in the Wasatch and Colorado drops visible albedo to 0.6 to 0.7 (Skiles and Painter 2017; not a December effect).
- Ageing parameterization used here: BATS (Dickinson et al. 1993) alpha_vis = alpha_0 (1 - 0.2 F_age), F_age = tau / (1 + tau), non-dimensional age tau growing 0.1 to 0.3 per day when cold.
- Engine values (src/lib.rs, linear 630 / 550 / 445 nm): fresh **0.94 / 0.955 / 0.96**, fully aged **0.76 / 0.765 / 0.75**, half of the ageing in 5 days.
- BRDF: strongly forward scattering at low sun, anisotropy factor up to 2 to 3 in the forward direction at sun zenith 60 to 80 deg (Painter and Dozier 2004; Dumont et al. 2010). Specular glints from facets ("sparkle") are individual crystals of 0.1 to 3 mm. Shadowed snow is lit by the sky and looks blue: under a clear sky the diffuse fraction is 10 to 20% of global irradiance and much bluer (the sky term in the shade carries it; no special case).
- Thin snow is translucent: under about 2 to 5 cm (SWE under 5 mm for fine grains) the ground albedo shows through (Wiscombe and Warren 1980). Not modelled yet.

**Cover in the Wasatch, measured for this layer** (SNODAS, `pipeline/snow`):
- 2026-10-01 (the default Dive date): no snow anywhere in the central Wasatch.
- 2026-11-18 to 21 storms then melt; 2026-12-05/06 storm: valley floor 6 to 7 cm (SWE 6 mm), central Wasatch mean depth 0.35 m (max 1.0 m), SWE 75 mm. On 2026-12-11 06 UTC the valley was melting (25% of cells with snow).
- 2012-06-25 (Valley View date): 3 of about 6,000 1 km cells of the Dive area with snow (high cirques near Twin Peaks, up to 44 cm). 2012 was a record low snow year in Utah.
- 1 km cells are rarely all-or-nothing in thin snow: on 2026-12-07 MODIS saw 48% cover where SNODAS had 3 to 10 cm, 82% at 10 to 30 cm, 88% above 30 cm (urban surfaces under today's city melt first: in the un-humaned valley, more snow would stay).

**Fresh snow scene used for snow-ice-0002:** 2013-02-01, after the 2013-01-27 to 31 storm. SNODAS at 06 UTC: 28 cm at the owner pose (40.701, -111.859), 38 cm at the SLC airport (NOAA GHCN-Daily USW00024127: 25 cm), 70 cm on Mount Olympus, 140 cm at Lone Peak, 89 cm on the Oquirrh crest. Depth grows with elevation in the data itself. MODIS Terra was 59% clear over the AOI that day (8% on 01-31). KSLC ASOS: broken deck at 5,500 ft at sunrise on 02-01, FEW at 6,000 ft at 00:53 UTC 02-02 (the sunset was clear enough). The first clear sunrise was 02-02 (FEW at 7,000 ft, -10 C, 26 cm). Field `20130201T1500`: cover MAE vs held-out MODIS 0.040 in the AOI.

**Spatial structure below 1 km.** Snow depth is fractal with dimension 2.3 to 2.5 below a break at 15 to 40 m, smoother above (Deems et al. 2006, airborne lidar, Colorado). Slopes above about 50 to 60 deg shed new snow as sluffs; slab avalanches start mostly on 30 to 45 deg (McClung and Schaerer 2006). Wind scours ridges and loads lee slopes (snow is 2 to 5 times deeper in lee pockets); conifers intercept up to 30 to 60% of a storm's snowfall on branches (Hedstrom and Pomeroy 1998), which falls or sublimates within days: the forest is whiter right after a storm.

## Representation per scale band

| Band | Representation | Source (data / procedural) | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Visible snow fraction per 0.05 deg cell, Northern Hemisphere; per 1/120 deg in the US region box | IMS 4 km daily (binary, analyst blend); SNODAS-driven field in the region | Textures are sampled at the footprint mip; mips are area means |
| B1 (200 to 10 km) | Same fields; region box blends into IMS over 0.1 deg at its edge | data | Box-edge agreement measured (`box_edge` metric) |
| B2 (10 to 1 km) | 1 km cells: ground fraction F from SNODAS depth and density through a fitted depletion curve; canopy hiding (1 - k canopy) | data plus 3 fitted parameters | Below a 4 km footprint the sub-data noise fades in octave by octave |
| B3 (1 km to 100 m) | Covered where F exceeds a planet-fixed threshold t = Phi(z), z = fbm3 normalized to the resolved octaves; shedding on steep slopes | procedural, seeded (layer 13) | Mean over a footprint stays F (tested, max error 0.016) |
| B4 (100 to 1 m) | Same, octaves down to 0.25 m: patches, rocks and tussocks through thin cover | procedural | Surface detail of the snow itself (grains, sastrugi, sparkle) from `materials` (not built) |
| B5 (under 1 m) | Snow surface micro-relief from 0.25 m (snow-ice-0002, shading normal only); not built: crystals, sparkle, sastrugi shapes; snow on branches and rocks | `materials`, `trees-conifer`, `terrain-micro` | n/a |

## Inputs

- **World date** (ADR 0020): `apps/stw` `--utc`; `--snow` without `--utc` uses 2026-12-07T20:30. The field built for that instant is loaded (`SnowField::for_instant`, tolerance 12 h) or startup fails with the pipeline command to build it.
- **Measured fields** (`$STW_DATA/derived/snow-ice/field/v1/<YYYYMMDDTHHMM>/`, built by `pipeline/snow/build.py`): `region.rgba8` (540 x 480 cells of 1/120 deg over 38 to 42 N, 114 to 109.5 W: R ground fraction, G 1 - k canopy, B sqrt(depth / 4 m), A age in quarter days), `global.r8` (IMS share, 0.05 deg, 0 to 90 N), `meta.json` (sources with sha256, licences, fitted parameters, metrics).
- **Sources** (all anonymous, public domain): SNODAS G02158 (NOAA NOHRSC, doi:10.7265/N5TB14TC; NSIDC HTTPS archive, 2003 to today, about 14 MB a day); MODIS MOD10A1 / MYD10A1 v6.1 (Hall and Riggs 2021, doi:10.5067/MODIS/MYD10A1.061; Planetary Computer COGs; evaluation and fitting only; Terra ends 2026-11-30 on the mirror); IMS G02156 (US National Ice Center, doi:10.7265/N52R3PMC; 4 km since 2004, 1 km since 2014). VIIRS VNP10A1 and ERA5-Land were not needed; NSIDC's own MOD10A1 distribution needs an Earthdata login, the Planetary Computer copy does not.
- **Canopy:** `layers/ecology/data/community_ids.csv` `cover_tree_q16` over LANDFIRE BpS (`derived/ecology/aoi/region_bps.tif`, about 57% of the box). A stand-in for ecology's `canopy_gap_fraction`; noisy (shrub communities carry tree cover).
- **Per frame:** `vis.depth`, camera, sun direction, terrain's Lambert weights (`sun_w`, `sky_w`).

## Outputs (contract)

GPU, per frame (`snow_ice.cover` pass, after `app.terrain_bridge`, before the material resolve):

```
snow_ice.surface  Rgba16Float, render size
  rgb = s x albedo_snow(age) x (S max(n.l, 0) + K (0.6 + 0.4 n.up))   in terrain shade units, no sun visibility
  a   = s = visible snow cover of the pixel (ground cover x canopy hiding)
```

The resolve mixes `c (1 - a) + rgb` over terrain's shade, then applies `light.sun_vis`. When terrain draws through `vis.buffer` and a real material resolve exists, the contract becomes per-pixel (cover, albedo, age) without lighting, and the resolve shades.

`snow_ice.bed` also fills `terrain.snow_bed`, the snow relief within 6 m of the eye, for terrain, grass and the blowing snow. `SnowIce::prepare_bed` returns the two rows that map a point to it. Channels, units and rules are in terrain's README, "Outputs" (ADR 0062, Proposed); this layer is the only writer.

CPU (`stw-snow-ice`):

```rust
SnowField::for_instant(utc, max_minutes) -> Result<(SnowField, offset_minutes)>
SnowField::sample(lat_deg, lon_deg) -> FieldSample { f_ground, vis, depth_m, age_days }
SnowField::regional(lat_deg, lon_deg, radius_m) -> (mean visible cover, mean snow albedo rgb)  // ADR 0016
albedo(age_days) -> [f32; 3]
cover_fine(f, zn, keep, cos_slope) -> f32, Octaves::z(point, footprint) // CPU twins
```

Proposed contract per planet-fixed cell (for `ecology`, `trees-conifer`, `materials`; needs an ADR when a second layer reads it): snow cover fraction of the ground, depth (m), age (days since the last snowfall of at least 3 mm SWE), density (kg m^-3), and a fresh-interception flag (snowfall within 2 days, cold) for branch snow.

**What snow needs from `materials` (ADR 0018, not reached into):**
1. A snow material function: prefiltered albedo with the grain and impurity spectrum above, micro-normals for wind ripples, sastrugi and sun crusts (0.01 to 1 m), roughness, and the mean-preservation contract per footprint.
2. A forward-scattering BRDF lobe (anisotropy factor 2 to 3 at grazing sun) and sub-pixel glints as a prefiltered statistic (sparkle density by footprint), never per-pixel random speckle.
3. Translucency for thin snow (ground albedo through under 5 cm).
4. Cover as an input mask, so rock, soil and snow materials blend by the snow fraction with the same mip rules.

**Hooks proposed to other layers:** `ecology` composes `s_vis` with its canopy gap fraction (replaces the placeholder canopy here); `trees-conifer` reads the interception flag for snow on branches; `atmosphere` already takes the snow-aware regional albedo from the app (ADR 0016 decision 5); `terrain` keeps its albedo pages snow-free and seasonal (ADR 0020 point 3).

## Budgets

- GPU time: **0.15 ms proposed** (from the material resolve line, 1.5 ms shared, ADR 0017), worst point the ground. Measured on the RTX 4070 SUPER (below): 0.23 ms p50, 0.51 ms p99 at the ground; 0.62 ms p99 at 10 to 100 km. **Over budget**, so `--snow` is off by default.
- Measured 2026-12-24 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 0b4e29da): 0.36 / 0.37 in the `fresh-snow` scene. The RTX 4070 SUPER has not been timed on this build.
- VRAM: about 35 MB: region 1.4 MB and global 17 MB with mips, plus `snow_ice.surface` 16.6 MB at 1080p.
- Disk: SNODAS raw 14 MB per day (900 MB for Oct to Dec 2026 plus 2 months of 2012), field 14 MB per instant.
- CPU: field load 0.2 s at startup; regional albedo when the nadir moves (288 samples).

## Metrics

| Metric | Bench scene / camera path | Target | Current (2026-12-11) |
|---|---|---|---|
| `snow-ice/cover_mae_vs_modis` (data accuracy) | `pipeline/snow/build.py`: f_vis vs MODIS Aqua FSC at 1 km, clear cells (> 90%), held-out half of a 20-cell checkerboard on the fit day; plus held-out days and Terra | at the sensor floor (Terra vs Aqua same day: MAE 0.095) | **0.180** on 2026-12-07 (bias -0.009, binary agreement 0.839; Dive area 0.212 / 0.716); held-out days: 0.092 (Terra 11-29), 0.143 (Aqua 11-29), 0.114 (11-30), 0.300 during the storm (12-06, bias -0.25); June 2012: 0.007. Depth > 0 baseline: 0.436 |
| `snow-ice/cover_vs_ims1km` (held-out product) | f_ground vs IMS 1 km binary on the fit day | binary agreement >= 0.9 | 0.812 (Dive area 0.768) |
| `snow-ice/footprint_mean_err` (rule 4) | `tests/cover.rs`, 60,000 points over 20 km, footprints 0.02 m to 1 km, F 0.1 to 0.9, flat ground | <= 0.02 | **0.016** (steep ground unmeasured) |
| `perf/snow_ice_ms_p99` | `stw --headless --snow --step 3`, golden path, 1920x1080, RTX 4070 SUPER exclusive | <= 0.15 ms | 0.51 ground, 0.87 at 3.2 to 10 km, 0.62 at 10 to 100 km, 0.23 above 100 km |
| `perf/snow_ice_drift_ms` | bench/snow/drift_timing.sh: owner pose looking down 15 deg at the near grass (heading 205), 2013-02-01T15:30, 1920x1080, `--trees --grass --forest --rock --taa on`; L40S, exclusive lock, SM clock sampled; drift on vs `STW_SNOW_DRIFT=0`, 2 interleaved runs each | per pixel: within noise of off; bake: one frame, under 2 ms | per pixel: snow_ice.cover p50 0.352 / 0.353 ms on vs 0.341 / 0.348 off (+0.008 ms, about 2%; the two off runs differ by 0.007), p99 0.362 vs 0.357 to 0.358. Bake (once per grass anchor, inside snow_ice.cover): about 0.8 ms at full clock (frame 0 of run 1, 1.13 ms against 0.30 steady). Run 2's frame 0 read 13.5 ms with the GPU still clocking up (grass.place 2.12 ms against 0.20 steady): about 1.3 ms at full clock. Full-clock share: on 97% and 80%, off 41% and 83% of samples. |
| `bench/snow` range band (snow-ice-0002) | `bench/snow/score.py`, owner view range band vs 10 CC/PD photos (`bench/references/snow-manifest.json`): exposure-free ratios | inside the photos' spread: shade_blue 1.3 to 2.1, sun_shade 1.9 to 2.7, snow_texture 0.07 to 0.28, dark_share 0.0 to 0.34 (forested) | alpenglow 2013-02-02T00:30Z, `--no-forest`, EV 12: shade_blue 2.05, sun_shade 1.83, snow_texture 0.14, dark_share 0.007; with `--forest` dark_share 0.25 from snow-free stand (ADR 0038) |
| `bench/snow` valley snow L* (as displayed) | owner view rows 620 to 1080 | photo snow field 84 | 31 (auto meter, sunrise), 66 at EV 12 |
| `snow-ice/box_edge_err` (B1 handoff) | IMS 4 km vs f_vis in the 12 cells inside the box edge | MAE <= 0.1 | 0.217 (bias -0.15) |

## Reference material for evaluation

- MODIS and IMS maps (above) for cover. MODIS Snow_Albedo_Daily_Tile for albedo (not yet used).
- Owner photos of the fresh snow on the Wasatch: `$STW_DATA/inbox/wasatch-snow-photos/` (needs-you item); empty on 2026-12-11. Evaluation only, never textures.
- Snow spectra: Wiscombe and Warren 1980; Grenfell et al. 1994 (Antarctic, 0.96 to 0.98 visible).

## Open questions

1. Cost: snow is static for a date, so the cover belongs in the `materials` PVT cache (ADR 0018) rather than per pixel per frame; or half-resolution evaluation. Which first?
2. During storms SNODAS lags MODIS (2026-12-06: model 0.60 vs measured 0.85). Fresh-snow scenes should be picked on the first clear day after a storm (as 2026-12-07), or nudge with MODIS where clear.
3. The valley-floor error (3 to 10 cm class) is partly today's city in MODIS: score on natural cells only once a human-footprint mask is shared by `pipeline`.
4. The shedding term moves the local mean on steep ground (not compensated). Measure against 1 m lidar slopes, or fold the expected shedding per cell into F offline.
5. The 2026-12-11 snowfall the owner watched: SNODAS for 12-12 and MODIS for 12-11 to 12-13 are not published yet; rebuild with `snow.build 2026-12-12T20:30` when they are.
6. Snow albedo is a flat colour per pixel (rule 9 placeholder) until `materials` provides the snow function; task to open in `materials` with the four needs above.

## Log

- 2026-12-12: `snow-ice-0002` (claude-agent-snow2), first fresh-snow scene for the owner:
  - Real date 2013-02-01 (SNODAS 28 cm at the pose). Fields built for 2013-01-31T15:00 and 2013-02-01T15:00.
  - The resolve keeps the snow part apart from materials' soil detail and the rock material.
  - Snow micro-relief, shading normal only, 0.25 to 16 m, prefiltered.
  - Shedding at any cover: F (1 - 0.8 steep); before, cliffs in fully covered cells stayed white. New test `steep_ground_mean_is_the_shed_expectation`.
  - `bench/snow` scorecard and 10 reference photos. ADR 0038 proposed (snow for the stand and grass).
  - Gallery 1450 to 1457.

- 2026-12-11: `snow-ice-0001` (claude-agent-snow1). M0 to M1. World date ADR 0020 (Proposed). `pipeline/snow` (SNODAS, MODIS, IMS fetchers, field builder with fit and scores). Crate `stw-snow-ice`: field, `snow_ice.cover` pass, CPU twins, tests (footprint mean 0.016, gnoise3 RMS 0.3046). `apps/stw --snow`. Fields for 2026-12-07T20:30 (fresh-snow scene) and 2012-06-25T21:00 (Valley View). Cover MAE 0.180 vs MODIS held out; 4070 SUPER 0.23 / 0.51 ms p50 / p99 at the ground (over the proposed 0.15). Gallery 910 to 913.
- 2026-12-12 (snow-ice-0003): the conifer stand reads `snow_ice.ground` (ADR 0038 point 2): it solves and pins snow-free as before, then lerps every ground term to the snow albedo by the cover before canopy and loads crowns by 0.5 x the interception share. Deciduous stand communities and the explicit broadleaf trees are leaf-off from the world date (point 4; trees-broadleaf-0003). Grass under snow: leaves shorter than 2 depths lodge, 30% of culms stand, explicit stems fade 5 to 40 m (assumptions, to climb against references). Alpenglow range band dark_share 0.238 to 0.046, sun_shade 5.29 to 3.10 (photos 1.9 to 2.7), shade_blue 1.10 to 1.87 (photos 1.3 to 2.1). Summer frames unchanged within noise at --warm 400. Low-sun sun colour vs libRadtran: filed as atmosphere-0016 and 0017.
- 2026-12-12 (snow-ice-0006): drift tails and mounds behind emergent grass tufts (ADR 0038 amendment 1). grass publishes `grass.emergent`; snow-ice bakes a 1024^2 x 0.08 m drift height map once per grass anchor. Tails are 12 H long (sourced range 0 to 35 H), capped at 3 m, 0.4 H deep, along the storm's two drift winds (KSLC, pipeline/snow/storm_wind.py). L40S timing (exclusive, clocks checked): per-pixel cost within noise (+0.008 ms p50 on snow_ice.cover); the bake is about 0.8 to 1.3 ms in the one frame after each re-anchor, which is a hitch for fast flight. Next if it shows in p99: bake in row slices over 4 frames.

### 2026-12-13. Event accumulation and melt (snow-ice-0007, experimental)

[ADR 0053](../../docs/decisions/0053-storm-cycle.md) proposes a shared event
for the ground, vegetation and [airborne snow](../weather/README.md). Use
--snow with STW_SNOW_EVENT=layers/snow-ice/tools/thaw.json at 2012-06-25T17:00
for the accelerated example. See the [model, units and controls](../../docs/research/snow-storm-0007.md).
Storm::at returns a Snapshot of two columns, canopy load, current and
deposition wind, solid rate and temperature. The measured survey remains
independent. No change to the reference budget or maturity.

| Test | Result |
|---|---:|
| Water residual per step in thaw and refreeze fixture | below 1e-9 mm |
| Peak test depth at hour 9 | 124 mm |
| Shaded vs exposed depth at hour 36 | 9 vs 0 mm |
| L40S 1080p forest trial 08, warm p99 cover off vs event | 0.258 vs 0.527 ms |
| Same trial, warm p99 airborne pass | 0.049 ms |

The opt-in path costs more at partial cover. The quick replay matched all
three paths but missed the clock gate. Full Dive qualification is open.

2026-12-13. Proposed ADR 0057 adds liquid rate, solar fraction and integrated
particle travel to storm samples. The particle clock runs at playback speed
while the pack follows the accelerated forcing. The gust path begins after
snowfall has stopped. See layers/weather for presets and limitations.

### 2026-12-13. Walking snow

The drift grid carries a porous tuft footprint for contact and short
directional occlusion. The analytic noise derivative already divides
by octave size. Multiply by 256 lattice units per metre to convert
to physical slope. Grove 88 uses gain 1.0, replacing the front's 2.1
compensation. The slope change applies to all relief-enabled snow.
Verify other events before promotion. Relief remains a shading effect.

### 2026-12-13. Close snow response

ADR 0060. In the 30 cm bare patch, grove 99 to 100, centre high-pass
standard deviation increased from 0.722 to 2.106 gray levels while mean
luma went from 118.90 to 119.28. Three filtered bands and a broad direct
term. Grove 103 adds a 1.95 mm band near the observer. The smallest
band cannot substitute for actual individual crystal geometry.

### 2026-12-13, winter contact (proposed ADR 0061)

The ground pass reads terrain.normal as well as vis.depth. Where the
depth normal has up component below 0.65 but the terrain slope gives
above 0.85, use terrain.normal for shedding and lighting. In the low
backlight walk this reduced dark components larger than 3000 pixels from
90 frames to 5 out of 420. This diagnostic includes blades and follows a
slightly different track after the crouch speed correction. Compare
grove-110 and 120. The vertical faces still affect sky visibility.

### 2026-12-13. Wind bed and contact prototype, ADR 0062

The live app passes grounded walking state, facing and storm history to
`SnowIce::prepare_bed`. A 512 by 512 grid with 25 mm spacing resolves
signed displacement, footprint compression, wind transfer and shelter.
The mesh follows this field out to 4 m and fades back to the original
surface by 6 m. Snow lighting uses a filtered slope across triangles,
a footprint-filtered tread, pressure-dependent attenuation and a broad
specular lobe. The grid precedes terrain. Grass placement can run before
it because placement reads height data independently of the depth pass.

The input storm integrates temperature, liquid content and wind over
five-minute intervals. The bed is a bounded procedural approximation
using the net transport direction, loose-snow exposure and a difference
of upwind and local fields. It is not a mass-conserving solver. Particles
read the surface at launch. Individual landing impacts do not update it.
Footprints use distance along the path, alternating sides, varying roll
and crust failure. Up to 4096 contacts are retained in memory. The newest
64 within 18 m are available to the shader. Leaving the ground breaks the
path. Time reversal clears history. No disk save or collision feedback.

Evaluation references include [snow bedform photos](https://csdms.colorado.edu/w/images/Kochanski_CSDMS_POSTER_May2018.pdf),
[wind-aligned erosion](https://www.hko.gov.hk/en/education/weather/meteorology-basics/00139-sastrugi.html),
[snow optics](https://nsidc.org/learn/parts-cryosphere/snow/science-snow)
and a [low-angle trail](https://www.svenskakyrkan.se/bilder/ikon/5001-Nationella-bilder/1227803.jpg?doprocessing=1&w=800).
These informed appearance. Coefficients are estimates, not field fits.

For contact regression use the valley preset with
`layers/weather/front/tracks.txt` at 51 degrees. Compare 127 (faceted),
128 (filtered), 131 (tread), 135 (pressure variation, capture drops).
The 1080p tuft walk on L40S measured 0.0273 ms p99 for the new pass in
138. The whole scene measured 9.348 ms GPU p99 vs 9.277 before in 124.

2026-12-13, proposed ADR 0065. `SnowField::path_for_instant` exposes the existing nearest dated field selection without raster I/O. The Wasatch clock now reuses 20130201T1500 across the sunset to sunrise jump. The redundant 2.98 s rebuild in flight 14 disappeared in flights 16 and 17.

### 2026-12-13, shared surface wind (weather-0006, review)

Storm snapshots integrate signed horizontal displacement separately from scalar travel and the mobile snow budget. The final wind continues advancing transport after precipitation ends. The settled pack remains unchanged. A one-second linear reversal from +4 to -4 m/s should give zero net displacement and 2 m of travel. See [proposed ADR 0074](../../docs/decisions/0074-surface-wind.md).

### 2026-12-24. Where snow lies inside a cell (snow-ice-0013, swarm scout-snowwater)

SNODAS gives the covered share F of a 1 km cell. Until now isotropic noise decided which part, so patches ignored ridges, gullies and the sun. `src/lay.rs` bakes a rank field from the terrain instead:

- **Score:** wind shelter Sx (largest upwind slope within 200 m, three azimuths; Winstral et al. 2002, distance from the glacier study S0022143020000921), hollows (height below the 15, 45 and 135 m mean), run-out below ground over the shedding slope, the day's direct sun with cast shadows, and the coarse cover-noise octaves so open flats still break up. Weights are estimates. Winter leans on wind, late melt on sun (`Season`).
- **Share kept:** the score becomes a normal rank within about 1 km, so cover = phi((z + probit F) / sd) covers F whatever the score is. Mips carry the rank deviation they lose, so any footprint has a closed-form cover. Tests: share within 0.03; mips to 64 m within 0.015 of the finest and 128 m within 0.03 (the closure takes a two-humped distribution as normal there).
- **Data:** three nested 1536 x 1536 grids, 4, 12 and 36 m cells (6, 18, 55 km), RGBA8 with 8 mips, 38 MB, rebaked on a worker thread when the camera leaves the 1/40 degree anchor cell or eight days pass. The first bake blocks.
- **Faces:** fresh snow leaves 20% of the cell's cover on steep ground, settled snow 3%, in the fine octaves only (cracks and ledges).
- **Dust:** old snow darkens and yellows as exp(-sqrt(kappa load)) (form of Kokhanovsky et al. 2018), more on ground the sun has melted down. Loads are estimates.
- **Same sign as the old cover:** snow lies where the noise is low, so flat ground keeps the patches it had and the two covers agree there.
- **Stills:** the first frame of a scene waits for its own field (`SnowIce::restart`).
- **Limits:** beyond the 55 km grid the old noise cover takes over with a hard switch. No cornices, no creep between storms, and the storm wind is a fixed west-northwest wind unless the field has a measured one. `STW_SNOW_LAY=0` restores the old cover for A/B.

### 2026-12-25. Snow as a thickness (ADR 0176, swarm water-snow-b2)

`src/depth.rs` replaces the rank field of snow-ice-0013 as the default on the same grids, texture and worker:

- **Balance:** the measured depth of the cell is moved by wind with mass kept over 1 km (Sx, hollows, 16 to 128 m drifts), then slides: what is over the holding depth of a slope goes to the lower neighbours, highest cell first (Gruber 2007). From March the sun and the air take it down to the measured depth.
- **Cover is a result:** snow shows where the thickness is over the ground's roughness, P(r < d) = tanh(d / z), z 1.5 cm on open ground and 30 cm (ledges) on walls. Mips are area means of thickness and cover.
- **Plants:** the MODIS share F also counts what stands out of the snow and probably, in the valley, roads and roofs (not measured). Beyond the drawn grass (30 to 160 m) up to 0.3 of the ground shows as plants, so the valley shows about 0.7 where F is 0.37.
- **Estimates, not measured:** holding depth (2.5 m at 35 degrees, one e-fold less per 6 degrees), both z, spring peak and melt by height, the 0.3.
- **Tests:** walls shed and fans fill, mass kept within 5 cm of 60, a 4 cm fall covers over 0.93 of open ground, mips keep both means, 4 m and 12 m grids agree within 0.10 in cover and 10% in thickness on wall, fan and plain.
- **Switches:** `STW_SNOW_DEPTH=0` the rank field, `STW_SNOW_LAY=0` the old noise, `STW_SNOW_SUMMER=1` June to August patches in shaded clefts without a measured field (off: all summer views and the cost must be checked first).
- **Limits:** the terrain mesh is not raised, no cornices, no tree wells. The day enters in steps of 8 days and a new bake swaps at once. A dead bake worker is started again without a word. The current mix (wall rules of run s2, drifts 0.22, ground z 1.5 cm) has not been compiled or rendered yet; the last commit that built is a85fedf12.
