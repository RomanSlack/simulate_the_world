# Layer: Lakes, ponds and marsh (`water-lakes`)

**Maturity:** M2 (Present: lakes in the live Dive, `water.surface` pass, water-lakes-0003)
**Bands:** B0-B4 (the Great Salt Lake from orbit down to a marsh pond at a few metres)
**Depends on:** `ocean` (shared `water_surface` module and `water.surface` pass, body table, wave machinery: see ocean Decision 2), `terrain` (lakebed and shore heights, including the USGS Great Salt Lake topobathymetric model through the pipeline), `planet-shape` (geoid and datum chain for lake levels), `data-pipeline` (water-body pages, natural lake levels, un-humaned lake works), `atmosphere`, `clouds`, `celestial` (light and sky, as for `ocean`), `render-core`, `core-coords` (`SimTime`), `procgen-core` (seeds), `wind` (later; ERA5 10 m wind from the clouds' day until then), `ecology` (emergent marsh plants that shelter ponds, later)
**Depended on by:** `soil` (shoreline distance, wet band, exposed lakebed), `ecology` (water depth for marsh zones, open water vs emergent vegetation), `water-rivers` (lake levels at river mouths), `fauna-aquatic` and `fauna-birds` (habitat), `sound-water` (shore and wave state), `wind` (roughness length over water, later), `lighting-gi` (water as a reflector), `bench`

## Purpose

Every body of standing inland water in the world, with the Great Salt Lake as the hero: where the water is (level, extent, shoreline), what it is made of (salinity and the optical properties that give it colour), and what wind does to its surface (waves, ripples, gust patches, glint). It publishes water bodies into the shared water renderer that `ocean` owns. It is **not** responsible for the ocean (`ocean`), flowing water and river channels (`water-rivers`, `water-flow`), the appearance of exposed lakebed, salt crust and wet sand (`soil`, which reads this layer's shoreline), marsh plants (`ecology` and plant layers), brine shrimp and fish as objects (`fauna-aquatic`), lake ice and snow on it (`snow-ice`, which reads `ice_mode` from here), or the wind field (`wind`).

## Decision 1: the Great Salt Lake level for the Natural Present is 4,207 ft (1,282.3 m), one undivided lake

The brief asked for a level and extent and whether to use the 1991 to 2020 lake or a natural baseline. Measured and published numbers:

| Candidate | Level (ft, USGS gauge datum NGVD29) | What it is |
|---|---|---|
| Measured 1991 to 2020 mean, south arm (Saltair, USGS 10010000) | **4,197.2** (range 4,192.0 to 4,204.2); north arm (USGS 10010100) 4,196.3 | Computed here from 10,958 USGS daily values. A real lake under 1991 to 2020 climate **with** human consumptive use and the causeway |
| USGS "historical average" | about 4,200 | Mean of the observed record since 1847, the level the pioneers met in 1847 and again in 1860 and 1982 (USGS Circular 913, Arnow 1984). The record after about 1870 is already lowered by diversions |
| Natural mean without consumptive use | **4,207 (1,282.3 m)** | Water balance model of 1847 to 2016 without consumptive use: "flat with a natural mean elevation of 1,282 m (4,206 feet)", figure: 1,282.3 m; consumptive use (about 1.8 billion m^3/yr, 63% agriculture) lowered the lake 3.4 to 3.6 m and cut its volume 48% (Wurtsbaugh et al. 2017, Nature Geoscience 10) |
| 1991 to 2020 climate, no consumptive use (this spec) | about 4,208 to 4,209 | Measured 1991 to 2020 mean plus Wurtsbaugh's 3.4 to 3.6 m (11.2 to 11.8 ft) |

**Chosen: 4,207.0 ft NGVD29 (1,282.3 m) as the annual mean, with a seasonal cycle.** Reasons:

1. ADR 0004 defines the Natural Present as **1991 to 2020 climate with human works and water use removed**. The only lake consistent with that is the no-diversion lake under 1991 to 2020 inflows. The measured 1991 to 2020 mean (4,197.2 ft) is 10 ft too low for that world because it includes diversions; using it would put a human-depleted lake in a human-free valley.
2. The two independent routes to the no-diversion level (Wurtsbaugh's 1847 to 2016 natural mean, 4,207; measured 1991 to 2020 plus the published depletion, 4,208 to 4,209) agree within about 2 ft. The published, peer-reviewed number is chosen over this spec's own arithmetic; the difference is inside the model's uncertainty.
3. It lies inside ADR 0004's stated range ("roughly 4,200 to 4,207 ft"), at its top. Research 03 suggested 4,204 as an unverified midpoint; this replaces it with a sourced value.

**Seasonal cycle** (measured here, 1991 to 2020 south arm, monthly mean minus that year's mean): May +0.88 ft, June +0.83, July +0.40, August -0.19, October -0.85, November -0.86, December -0.73, January -0.19, March +0.49. The Dive's date (21 June) therefore has the lake at about **4,207.8 ft**. Multi-decadal swings (the real lake ranged 4,191 to 4,212 ft since 1847) are a `time-slider` concern, not the baseline.

**Why the exact number matters.** The lakebed is extremely flat: between 4,200 ft (about 1,700 sq mi, 4,400 km^2; 16 million acre-feet, mean depth 4.5 m; Circular 913) and the 1873 high of 4,211.5 ft (about 2,400 sq mi), each foot adds about 60 sq mi (158 km^2). At 4,207 ft the lake covers **about 2,100 sq mi (5,500 km^2)** by linear interpolation of those two published points (to be replaced by the USGS elevation-area-volume table, `water-lakes-0002`), holds about 24.6 million acre-feet (30 km^3), and is about 175 x 280 px from 400 km. One foot of level error moves the west and north shorelines by hundreds of metres to kilometres, so the level and the lakebed must go through **the same vertical datum chain** (Decision 2).

**Consequences, cross-cutting:** the shoreline decides where `soil` puts salt crust and wet mud, where `ecology` puts marsh belts, and where `terrain` shows exposed lakebed. The value and its datum should be written into ADR 0004 so every layer uses one number: a proposed amendment is appended to [ADR 0004](../../docs/decisions/0004-baseline-epoch.md) (human acceptance needed).

**One lake, not two.** No 1959 railroad causeway, no Bear River Bay and Farmington Bay dikes, no evaporation ponds (`data-pipeline` un-humaning). Consequences for the look:

- **Salinity about 13 to 17% by weight (about 150 to 190 g/L), one mixed water body.** Before the causeway, salinity varied inversely with level: 15% in 1869 near the historic high, 21% in 1930 about 10 ft lower (Circular 913). Holding the lake's dissolved load constant ("almost 5 billion tons") at 30 km^3 gives 147 g/L. Nominal 15%, four to five times seawater.
- **No pink north arm.** Today's red-purple Gunnison Bay is a causeway artefact: cut off from fresh inflow, it sits at saturation (about 27%), where carotenoid-rich *Dunaliella salina* and halophilic archaea (bacterioruberin) dominate. At 15% the whole lake is the green-to-turquoise of *Dunaliella viridis* water, like today's south arm at similar salinity.
- **Colour bands are a salinity gradient, not an arm split:** brown-green brackish water off the Bear, Weber and Jordan deltas, where Bear River Bay and Farmington Bay are open "estuaries" (Wurtsbaugh 2017 calls them brackish); green-turquoise open lake; pink to red only in isolated evaporating pools and salt pans on the west and north mudflats in late summer, where brine concentrates toward saturation. Satellite views also show orange-brown windrows of floating brine shrimp cysts in autumn (not on 21 June).
- **Brine shrimp (*Artemia franciscana*) and brine flies (*Ephydra*) thrive** at this salinity (Wurtsbaugh 2017 sets 130 g/L as the restoration target and notes reproduction fails above about 200 g/L). Shrimp grazing drives a seasonal algae cycle (winter-spring bloom, clearer summer water; Belovsky et al. 2011, Ecosphere 2(3); measured by water-lakes-0004: USGS Secchi depth in Gilbert Bay 2.1 to 3.7 m from May to September against 0.5 to 0.8 m from November to April; June surface chlorophyll at natural-range salinity 0.36 and 1.1 mg/m^3 in 2015 and 2021 but 20 mg/m^3 in the 2022 bloom, so June is usually but not always clear; see Colour reference below).

## Decision 2: a water surface is a level on the geoid, and the shoreline comes free from terrain

- A lake's surface is an equipotential: constant orthometric height H. Ellipsoidal surface height = H + N, where **N comes from the same geoid model the lakebed heights went through** in the pipeline (the USGS topobathymetric model is NAVD88 in metres, so GEOID18 for the bed means GEOID18 for the level). Mixing EGM2008 for the water with GEOID18 for the bed would tilt the water against the bed by their difference, a shoreline error of kilometres on the flat margins. The gauge level (NGVD29 feet) is converted to NAVD88 once in the pipeline (USGS publishes Great Salt Lake datum corrections; VERTCON offset at the lake is UNVERIFIED here, `water-lakes-0002`).
- **The shoreline is not data.** Where the camera is close enough that `terrain` renders at or below data resolution, the shoreline is the per-pixel intersection of the water surface with the terrain surface (depth test against the bed). `terrain`'s procedural refinement below data resolution then gives sub-metre shoreline detail for free, and it agrees across bands because the terrain does (terrain guarantee 4).
- **At coarse bands that intersection is wrong**, because a coarse node's mean heights straddle a level that the fine data crosses in a mosaic (1 ft over kilometres). So the pipeline writes a **water coverage page**: the fraction of each cell's finest data samples that lie below the level and are connected to the lake. Coarse bands blend water over terrain by that fraction; the handoff to the per-pixel intersection happens when terrain nodes reach the finest data level, cross-faded over one level. Coverage pages are area-weighted means of their children, so B0 shows exactly the water area B3 shows (`lakes.coverage_consistency`).
- **Depth** for colour is water surface minus bed along the view ray, from the depth before the water cluster group (`vis.depth_solid`, the render-core request in the ocean spec). Lakes with no bathymetry (most ponds, Utah Lake until a survey is ingested) get a bed synthesized from shore distance and a maximum depth per body, clearly marked as procedural in the provenance page.

## Decision 3: wind is the main driver of what a lake looks like

On a lake, the slope statistics that make glint and sky reflection come from local wind, and local wind varies on scales a camera sees from B1 down. Coupling, all through the shared slope budget (ocean Decision 4):

- **Mean roughness:** Cox-Munk mean square slope from the local 10 m wind. Cox-Munk was measured on the open ocean; short-fetch and brine effects (more viscous, denser water; slower growth since the air/water density ratio drives growth) are measured, not assumed (Open questions).
- **Waves:** a fetch-limited JONSWAP spectrum per pixel from wind speed and the **fetch in the wind's direction** (16 directions per sample, precomputed by the pipeline), TMA depth limitation, Elfouhaily short waves. Great Salt Lake at 10 m/s: Hs 0.51 m and peak wavelength 12.5 m at 10 km fetch, 1.14 m and 36 m at 50 km (deep-water fetch laws, Hasselmann et al. 1973; depth shortens these). A 100 m pond at 5 m/s: Hs 2.6 cm, peak wavelength 0.37 m.
- **Gust patches ("cat's paws") and calm lees:** the `wind` layer's gust field modulates roughness with a zero-mean field, so dark and bright patches move across the water without changing the block-mean reflectance; sheltering behind shores, cliffs and tall marsh vegetation lowers wind to glassy calm (from `wind`, later). Until `wind` exists: the ERA5 snapshot's 10 m wind, uniform per lake, plus a procedural gust field from `procgen-core`.
- **Slicks:** foam lines and surfactant films (and the autumn cyst windrows) use Cox-Munk's slick roughness (0.008 + 1.56e-3 W), the familiar smooth streaks on lakes.
- **Response:** ripples respond within seconds (viscous decay time 1 / (2 nu k^2) for 1.7 cm capillary waves: about 3.7 s in fresh water, about 3.1 s in 15% brine), so gust patches track the gust field directly at M2; longer waves are taken as stationary for the given wind (fetch-limited, not duration-limited) until a time-dependent model is justified.

## What reality looks like

| Quantity | Value | Source |
|---|---|---|
| Great Salt Lake level, measured 1991 to 2020 | south arm mean 4,197.2 ft (4,192.0 to 4,204.2), north arm 4,196.3 ft; annual means fell from 4,201.4 (1991) and 4,203.0 (1999) to 4,193.2 (2016); seasonal cycle +0.88 ft (May) to -0.86 ft (November) | USGS NWIS daily values, sites 10010000 and 10010100, parameter 62614 (NGVD29 feet), computed in this spec |
| Natural level (no consumptive use) | 1,282.3 m (4,207 ft); consumptive use lowered it 3.4 to 3.6 m, volume -48%, area about -50% | Wurtsbaugh et al. 2017, Nature Geoscience 10, 816-821 |
| Historic range | 4,211.5 ft (1873; about 2,400 sq mi) to 4,191.35 ft (1963) before the 1986-87 high (4,211.6) and the 2022 low (about 4,188.5) | USGS Circular 913; research 03 |
| Area and volume at 4,200 ft | about 1,700 sq mi (4,400 km^2), 16 million acre-feet (19.7 km^3), mean depth 4.5 m | USGS Circular 913; arithmetic |
| Area and volume at 4,207 ft | about 2,100 sq mi (5,500 km^2), 24.6 million acre-feet (30 km^3) | linear interpolation of Circular 913's two points; replaced by the USGS elevation-area-volume table (NAVD88) in water-lakes-0002 |
| Salinity, undivided lake | 15% (1869, near high), 21% (1930, about 10 ft lower), saturated about 27%; constant-load estimate at 4,207 ft about 147 g/L; nominal 13 to 17% | USGS Circular 913; arithmetic |
| Brine optics and physics at 15% NaCl-like brine | refractive index about 1.361 (fresh 1.333): Fresnel R0 0.0234 vs 0.0204 (15% more reflective at normal incidence); density about 1.11 g/cm^3; viscosity about 1.3x fresh; freezing point about -11 C (the main lake does not freeze; fresh bays can) | NaCl solution tables (CRC Handbook), arithmetic; GSL brine is about 90% Na and Cl by weight (Circular 913) |
| Colour organisms | *Dunaliella viridis* (green) in the main lake; *D. salina* and halophilic archaea (pink-red) only near saturation; brine shrimp *Artemia franciscana* and brine flies *Ephydra* | Circular 913 (salinity); Wurtsbaugh 2017; research 03 fauna list |
| Lakebed features visible in clear shallow water | oolitic sand (white beaches and shoals), microbialite mounds (dark) on the shallow floor | research 03; coverage figures UNVERIFIED |
| Utah Lake | fresh, about 380 km^2, mean depth about 3 m; today very turbid (mean Secchi depth 0.25 m in 2022, wind resuspension, carp introduced in the 1880s); historically a clear-water lake with submerged macrophytes (stoneworts, sago pondweed) and hardstem bulrush margins; freezes most winters | Utah Legislature 2026 interim report (Secchi); Utah DEQ Utah Lake reviews (historical clear state); area and depth from general references (Wikipedia), UNVERIFIED |
| Alpine tarns near the landing site | glacial tarns in the cirques around Broads Fork Twin Peaks (Lake Blanche and its neighbours in Mill B South Fork; Red Pine and White Pine lakes to the south): the nearest standing water to the Dive's landing, seen at about 1 to 3 km from the summit (distances UNVERIFIED, measured in water-lakes-0003); clear, oligotrophic, deep blue-green; at about 2,700 m they may still carry ice on 21 June (UNVERIFIED) | local geography; to be measured from data |
| Fetch-limited waves | 5 m/s: 100 m fetch Hs 0.026 m, Tp 0.49 s; 1 km 0.081 m, 1.05 s; 10 km 0.26 m, 2.2 s. 10 m/s: 10 km 0.51 m, 2.8 s; 50 km 1.14 m, 4.8 s; 100 km 1.62 m, 6.1 s | Hasselmann et al. 1973 fetch laws (dimensionless energy 1.6e-7 chi, peak frequency 3.5 chi^-0.33), deep water, computed in this spec |
| Slope statistics and glint | as `ocean` (Cox-Munk); for brine use n = 1.361 | Cox and Munk 1954 |
| How big the lake looks | 5,500 km^2 is about 7 x 11 px from 10,000 km, 175 x 280 px from 400 km; from Twin Peaks (3,453 m) the lake's east shore is about 45 km away at 48 m per pixel, so on The Dive's descent and landing the Great Salt Lake is always statistical (glint and colour), never explicit waves | arithmetic (935 px/rad) |
| Natural ponds and marsh | Jordan River as a meandering, beaver-dammed channel with oxbows, marsh and spring-fed ponds (Warm Springs area); fringe wetlands around the lake with hardstem and alkali bulrush, cattail; pioneers recorded bulrushes up to 15 ft | research 03 sections 2 and 3 |

## Representation per scale band

| Band | What lakes are here | Representation | Source | Handoff to next band |
|---|---|---|---|---|
| B0 (10,000 to 200 km) | The Great Salt Lake as a green-turquoise shape with brown bays; Utah Lake, Bear Lake (turquoise from calcite); other natural lakes worldwide | Water coverage page blended over terrain; one row per body in `water.body_table` (IOP set, n, level); glint and sky reflection from the shared statistical BRDF with the snapshot wind; colour from the body IOPs plus a salinity/colour field near river mouths | Pipeline pages (Great Salt Lake from the topobathymetric model at the chosen level; elsewhere natural lake polygons, see water-lakes-0008); ERA5 wind | none: same shading in every band |
| B1 (200 to 10 km) | Delta plumes, shallow shoals and oolite, gust patches, slicks; the "glint" moment of The Dive | Same, plus bottom term where depth < a few metres (bed albedo from the `soil`/lakebed class), zero-mean gust modulation of roughness, slick streaks | same, plus `procgen-core` gust and slick fields | **B1 to B2:** coverage blend hands off to the per-pixel plane-terrain intersection when terrain reaches its finest data level (one-level cross-fade); wave normals fade in by footprint (36 m waves reach 2 px at about 17 km) with the BRDF narrowing by the resolved slope variance |
| B2 (10 to 1 km) | Wind waves as moving texture on the big lakes; foam lines; tarns from Twin Peaks | Shared FFT cascades (fetch-limited JONSWAP + Elfouhaily, tile lengths chosen per body from fetch, e.g. 256 m, 29 m, 3.4 m for the Great Salt Lake) as normals; shoreline per pixel | spectrum from wind and fetch pages | **B2 to B3:** geometric displacement fades in within about 2 km (8 px per wavelength) |
| B3 (1 km to 100 m) | Waves with geometry, swash and run-up band on the shore, reflections of mountains in calm water | Displaced water clusters; run-up band published to `soil` (width from Hs and beach slope); reflections from `lighting-gi` (request below) with sky fallback | same | **B3 to B4:** larger cascades fade out as the near cascade covers the footprint |
| B4 (100 m to 1 m) | A marsh pond or tarn edge: ripples, the bed seen through the water, plant stems in the water | Near cascade only (tile about 1 to 8 m, capillary-gravity range), refraction of the bed through depth (from `vis.depth_solid`), Fresnel-weighted reflection; emergent stems from `ecology` are ordinary geometry that the water surface intersects | procedural, seeded by body id and cascade | terminal for this layer; water below 1 m (droplets, surface tension, microorganisms) is `micro-water` (B5-B6) |

## Inputs

- `ocean`: `water_surface` module (BRDF, upwelling, spectrum, FFT), `water.surface` and `water.waves` passes, `water.body_table` (this layer writes rows 1 and up).
- `terrain`: bed height (`terrain_height`, `height_at`), node data level (to switch coverage blend to per-pixel intersection).
- `planet-shape`: geoid N (the same model as the bed's datum chain, per Decision 2).
- `data-pipeline`, new page layers in `stw.hpage/1` (proposed layer ids, to be registered in the pipeline spec): `water_body` (u16 body id per sample, 0 = none), `water_coverage` (u8 fraction, connected-component aware), `water_fetch` (16 x u16 metres per sample at about 200 m, per direction), `lakebed_class` (u8: oolite sand, mud, microbialite, rock, vegetated); and a body table in the build manifest (level, datum, monthly anomaly, salinity, IOP set, max depth for synthesized beds, provenance).
- `atmosphere`, `clouds`, `celestial`, `render-core`, `core-coords`, `procgen-core`: as `ocean` lists them.
- `wind` (later): 10 m wind and gust field at a point and time, sheltering. Until then the `stw.ocean.snapshot/1` 10 m wind.
- `ecology` (later): emergent vegetation density per marsh cell (shelter from wind, fraction of open water).

## Outputs (contract)

CPU (`stw-water-lakes`):

```rust
pub enum WaterKind { SalineLake, FreshLake, Pond, Marsh }
pub struct LakeBody {                         // one row per body; versioned with the world build
    pub id: u16, pub kind: WaterKind, pub name: &'static str,
    pub level_orthometric_m: f64,             // annual mean, in the bed's vertical datum (NAVD88 for the Great Salt Lake)
    pub monthly_anomaly_m: [f32; 12],         // seasonal cycle (Great Salt Lake: measured 1991 to 2020)
    pub salinity_g_per_l: f32,                // 150 nominal for the Great Salt Lake
    pub n_water: f32,                         // refractive index from salinity
    pub iop_set: u16,                         // index into the IOP table (absorption and backscatter of water, algae, CDOM, minerals)
    pub ice_mode: IceMode,                    // NeverFreezes | Seasonal(month mask) ; read by snow-ice
    pub bed_provenance: BedSource,            // Measured | Synthesized { max_depth_m }
}
pub struct WaterSample { pub body: u16, pub surface_h_ellipsoidal: f64, pub depth_m: f32, pub coverage: f32 }
pub fn water_at(pos: WorldPos, t: SimTime) -> Option<WaterSample>;   // level includes the seasonal anomaly at t
pub fn shore_signed_distance_m(pos: WorldPos, t: SimTime) -> f32;   // negative in water; for soil and ecology
pub fn fetch_m(pos: WorldPos, wind_dir_rad: f32) -> f32;
pub fn runup_band_m(pos: WorldPos, t: SimTime) -> f32;              // vertical extent of the wet swash band
```

GPU: rows of `water.body_table`; resident `water_body`, `water_coverage` and `water_fetch` pages, readable in the `water.surface` pass; shader functions `lake_water_at(pos_rel_camera)` and `lake_fetch(pos_rel_camera, wind_dir)`.

Shader include `shaders/rain_impacts.slang`, used by this layer's `lakes.slang` and by `apps/stw` (`runoff.slang` for the runoff film, `app.slang` for puddles): `rain_impacts(q, t, foot, intensity) -> float2`, the surface slope (rise over run, along the two axes of `q`) of the ring waves of single drops.
- `q`: metres in the caller's tangent plane from an origin that stays fixed while it rains; keep it within about 1 km, or f32 loses the millimetre waves. `t`: seconds. `foot`: pixel footprint in metres. `intensity`: 0 to 1, the caller's scale, not mm/h.
- Drops fall on a 12 cm lattice, at most one per cell every 0.4 s, by integer hash of the cell and the 0.4 s step. The lattice belongs to the caller's `q`, so two surfaces do not share drops.
- It fades out from 6 to 16 mm of footprint and returns 0 beyond. The caller owns the lost roughness: `lakes.slang` adds 0.0018 x intensity^2 to its slope variance over the same range; the two users in `apps/stw` add none.
- Not to change without `apps/stw`: the signature, slope as the result, the fade range. Another user must add the file to its `build.rs` (include path and `rerun-if-changed`).

Guarantees: (1) the water surface of a body is exactly level in its vertical datum (equipotential); (2) coverage pages aggregate exactly (area-weighted) from children; (3) the shoreline the renderer shows at B3-B4 is the zero of `shore_signed_distance_m` within one terrain cell; (4) body ids and the body table are deterministic per world build; (5) the wave field is ephemeral and a pure function of (position, `SimTime`, wind, body, seed), as in `ocean`.

## Budgets

- **GPU time:** inside the shared `pass.water` <= 0.4 ms (ocean spec, proposed as a sub-line of Material resolve). Lake share on the golden paths: about 0.05 ms on `dive-orbit-to-grass` (lakes are a few hundred pixels from orbit and a small part of the frame at landing), up to the whole 0.4 ms on `valley-flyover` frames where the lake fills the screen (land material cost is then near zero, which is the argument for the shared line). Explicit-wave cascades for lakes are counted in `water.waves`, about 0.05 to 0.1 ms, only when explicit-wave water is within about 17 km.
- Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450), `water.surface` with waves: Dive at 148 km 0.20 / 0.21, 31 km 0.12 / 0.14, owner 0.02 / 0.03. The two scene copies add 0.03 / 0.03. No view stands at a lake. The RTX 4070 SUPER has not been timed on this build.
- **VRAM:** budget 32 MB: Great Salt Lake fetch pages (5,500 km^2 at 200 m is 138,000 samples x 32 B = 4.4 MB), resident body and coverage pages around the camera (about 8 MB), IOP and spectrum tables (under 1 MB), margin.
- **Disk:** budget 0.5 GB: water body, coverage, fetch and lakebed-class pages for the Salt Lake showcase region and global natural lakes at coarse levels.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `lakes.gsl_area_err` (data accuracy): Great Salt Lake area at the chosen level from water coverage pages vs the USGS elevation-area-volume table at the same level after datum conversion | CPU, pipeline build of the Salt Lake region | <= 1% | not measured vs USGS table; built area 6,080 km2 (June, 4,207.83 ft), 5,952 (January, about the annual mean), 5,894 (October) |
| `lakes.shoreline_err_m` (data accuracy): distance between the renderer's shoreline (CPU `shore_signed_distance_m` zero, cross-checked against the material-id buffer in nadir views) and the topobathymetric model's contour at the level, on 1,000 fixed transects | `bench/scenes/lakes/gsl-shore-transects`, `valley-flyover` frames at 1 to 3 km | median <= 2 m, p95 <= 10 m (provisional; the margins are nearly flat) | not measured |
| `lakes.coverage_consistency` (consistency contract): water fraction per coarse cell vs area-weighted mean of its children; rendered lake area from 400 km vs 3 km views downsampled to the same footprint | all coverage pages of a build; `bench/scenes/lakes/lod-pair-gsl` | <= 1 u8 step per page; <= 2% area | **pass** (2026-12-12, page part only, test `coverage_pyramid_aggregates`): parent vs mean of children <= 1 u8 step; total area kept within 0.1% down to the 44 x 40 mip. Rendered 400 km vs 3 km pair not measured |
| `lakes.colour_err` (data accuracy, colour): rendered nadir Rrs of the open Great Salt Lake at 440, 550, 680 nm vs Landsat 8/9 OLI Collection 2 surface reflectance (bands 2, 3, 4) over the south arm on dates when its measured salinity was within the natural 13 to 17% range, same month and sun. Model Rrs is band-averaged over the OLI spectral response (OLI band 4 is 636 to 673 nm, not 680) | `bench/scenes/lakes/gsl-colour` (CPU model now: `tools/colour_err.py score`; nadir render later) | <= 25% per band (provisional) | **Render (2026-12-12, water-lakes-0009, live engine L40S, `tools/colour_render.py`, nadir 3 km, 21 June 18:00 UTC, fixed camera; model / measured total radiance, R G B):** body colour at 1 m/s wind: Utah Lake vs HLS June 2023 (held out) 1.01 / 1.00 / 1.10 **pass**; GSL vs Landsat June 2015+2021 (clear state) 1.15 / 1.00 / 1.16 **pass**; GSL vs all 9 June scenes 0.40 / 0.73 / 1.08 FAIL (the median mixes in the 2022 bloom). At the engine's 4 m/s placeholder wind: Utah 1.31 / 1.20 / 1.37, GSL clear 3.93 / 1.48 / 1.76, FAIL: Cox-Munk glint at the overpass geometry (about 0.01 /sr, spectrally flat), far above what the Landsat red band (0.004 /sr total) allows, so the lake's real morning slope variance is much lower (water-lakes-0005). CPU model (OLI bands): Utah fit 2020-2022, held-out 2023 10 / 0.3 / 0.8% (B2/B3/B4); GSL fit 2015+2021 7.5 / 15 / 8%, held-out 2022 bloom 0.6 / 55 / 77% FAIL. Earlier (2026-12-11, gsl_open before the refit): vs all 9 June scenes -23 / -27 / -8% |
| `lakes.wave_stats_err` (physics): Hs and Tp of the generated wave field vs the fetch-limited relations for (5 m/s, 1 km), (10 m/s, 10 km), (10 m/s, 50 km) in deep water | CPU, FFT field statistics over 600 s of `SimTime` | <= 10% | **pass, 2.8%** (2026-12-12, step B.1, `wave-stats`, slope budget applied): Hs -2.8 / -2.0 / -1.5%, Tp -0.5 / -0.7 / 0.0% for (5 m/s, 1 km) / (10, 10 km) / (10, 50 km); 12,000 frames x 1,024 points, 3 cascades summed by bilinear sampling |
| `water.mss_vs_coxmunk` (physics, shared with `ocean`) | lake spectra at 2 to 15 m/s | total within 5%, residual >= 0 | **pass, 1.5%** worst component (2026-12-12, `wave-stats --budget`, W 2 / 3 / 5 / 7 / 10 / 15 m/s x fetch 1 / 10 / 50 km): generated FFT slope variance (exact at grid nodes) plus BRDF residual vs the lake total (Cox-Munk x fetch factor), per component along and across the wind; residual >= 0 in all 18 cases |
| `lakes.lod_radiance_delta` (consistency contract): mean radiance per 200 m block, explicit waves from 1 km vs statistical BRDF from 30 km, downsampled | `bench/scenes/lakes/lod-pair-gsl`, W = 5 and 10 m/s, sun at 30 and 60 deg | <= 3% mean, <= 8% p95 | **Pass (2026-12-12, step D, same method, `tools/step_d_checks.sh`): eye mean 0.6%, p95 3.9%, worst cell +6.0% (sun 60 / 10 m/s toward the sun); 5 to 40 m diagnostic -2.9 to +12.9%, now set by glint (sky reflection within +-3.1%, upwelling within +-1.2% at 5 to 80 m); far 0.0%.** Step C, for comparison: **Pass (2026-12-12, step C, live engine L40S, quick 960x540, scored from the lakes pass's float dump `STW_LAKES_TERMS`, about 330 frames per arm, `tools/step_c2_checks.sh`).** eye (1.8 m above Gilbert Bay, log2 range bands 40 m to 5.1 km, 8 cases, 30 cells): mean 1.3%, p95 6.2%; worst cells -7.5% (sun 60 / 5 m/s toward the sun, sun 30 / 5 m/s right); 5 to 40 m diagnostic (cells smaller than the peak wave): -6 to +8%, mostly the sky reflection, 5 to 13% low with explicit waves. far (1,000 m, 200 m cells): 0.0% (the cascades are fully faded there). Earlier numbers from tone-mapped stills (22% / 78% at first, 1.9 / 14.4% before the float dump) are void: they inverted the StandIn curve on stills taken with `--stand`'s DoRF response, and clipped glint |
| `lakes.reflection_flip` (lighting): calm-water reflection of the surrounding cirque and sky | `bench/scenes/lakes/tarn-calm` vs Mitsuba 3 at 1,024 spp with identical geometry | FLIP <= 0.10 (provisional) | not measured |
| `water.waves` GPU ms p99 | full-screen lake (`tools/wave_timing.sh`, GSL eye height, 1920x1080) | <= 0.1 ms | **0.015 ms** (2026-12-12, **L40S** pod, exclusive lock, 2,490 to 2,520 MHz P0 sampled every 100 ms, 60 timed frames): 2 dispatches x 768 workgroups of 128 threads |
| `pass.water` GPU ms p99 (shared) | `dive-orbit-to-grass`, `valley-flyover` | <= 0.4 ms | **0.186 ms** at a full-screen lake with waves (+0.015 `water.waves`), 0.167 without (2026-12-12, L40S, same run as `water.waves`; the 3 x 3 sky quadrature of step B doubled it from 0.085). Earlier: 0.034 ms (2026-12-12, **L40S** pod, exclusive lock, 2,520 MHz P0 sampled; `dive-orbit-to-valley-wgs84` frames 1200 to 2600 step 2 at 1920x1080, lakes only; the pass is one full-screen draw, so its cost is near constant whatever the lake fills) |

Realism (from M3, after the human validation study): photo-matched views of the Great Salt Lake from the Wasatch benches and of Lake Blanche from its shore (evaluation only, `bench/references/`), compared on water-class patches with the engine's material-id buffer.

## Colour reference and IOP sets (water-lakes-0004)

**Reference.** There is no photograph of the natural lake, so the reference is today's south arm (Gilbert Bay) on dates when its measured surface salinity sat in the natural 13 to 17 wt% range. Pipeline: [`tools/gsl_ref.py`](tools/gsl_ref.py) (fixed and rerunnable; Landsat read by windowed COG range requests from Microsoft Planetary Computer, only the boxes, about 10 MB of downloads in total).

- Salinity: USGS surface samples (depth <= 1 m) at 7 open Gilbert Bay sites via the Water Quality Portal, 2013 to 2024, per-date median; g/L converted to wt% through NaCl solution density (CRC Handbook; 13% = 142 g/L, 17% = 191 g/L). 189 sampling dates, 64 in range (late 2014 to 2016, late 2020 to early 2023): [`gsl_south_arm_salinity.csv`](../../bench/refs/public/lakes/gsl_south_arm_salinity.csv).
- Scenes: Landsat 8/9 Collection 2 Level-2 within 10 days of an in-range date (142), at least 95% clear water in a box by QA_PIXEL (101), QC against LaSRC over-correction (any visible Rrs <= 0 or Rrs(B5) < -0.005 /sr: 19 rejected, mostly winter): **82 scenes, 9 in June** (2015, 2021, 2022).
- Boxes: three fixed open-water boxes ([`gsl_open_water_polygons.json`](../../bench/refs/public/lakes/gsl_open_water_polygons.json)), each at least 3.4 km from any non-water pixel at the 2022 low ([`gsl_polygon_check.json`](../../bench/refs/public/lakes/gsl_polygon_check.json)).
- Rrs = SR / pi per pixel, median per box, median of boxes per scene, then median and IQR over scenes: [`gsl_rrs_reference.json`](../../bench/refs/public/lakes/gsl_rrs_reference.json) (groups: all, June, May to July, June to September, each month, odd and even years) and per scene and box [`gsl_rrs_scene_box.csv`](../../bench/refs/public/lakes/gsl_rrs_scene_box.csv).
- Caveats: L2 SR is LaSRC, a land algorithm (no glint or sky-reflection removal, land aerosol model); Landsat over water is known to be biased by such corrections (Pahlevan et al. 2017, RSE 190), size here UNVERIFIED. Subtracting band 7 (a crude glint and aerosol bound) changes June Rrs by -11% (B2), -5% (B3), -4% (B4). Today's south arm is 3 to 5 m shallower than the natural lake and behind the causeway; the boxes lie over the deep basin, so bottom reflectance is neglected.

| Reference Rrs (1/sr), median (IQR) | B2 (452 to 512 nm) | B3 (533 to 590 nm) | B4 (636 to 673 nm) |
|---|---|---|---|
| June, 9 scenes | 0.0141 (0.0131 to 0.0149) | 0.0250 (0.0189 to 0.0352) | 0.0104 (0.0045 to 0.0183) |
| June 2015 and 2021 (grazed, clear), 4 scenes | 0.0103 to 0.0140 | 0.0185 | 0.0039 to 0.0044 |
| June 2022 (bloom, chl about 20 mg/m^3), 5 scenes | 0.0142 | 0.0352 | 0.0183 |
| June to September, 31 scenes | 0.0131 | 0.0206 | 0.0070 |
| January, 5 scenes | 0.0077 | 0.0362 | 0.0161 |
| all months, 82 scenes | 0.0101 | 0.0262 | 0.0104 |

**Grazing season.** Brine shrimp graze the algae down in summer (Belovsky et al. 2011, Ecosphere 2(3); Wurtsbaugh 1992, Oecologia 89, citation not re-read here). Measured in the same data: Secchi depth 3.65 m (May), 3.0 (June), 2.1 to 2.6 (July to September), 1.4 (October), 0.5 to 0.8 (November to April) ([`gsl_secchi_monthly.csv`](../../bench/refs/public/lakes/gsl_secchi_monthly.csv), USGS 2006 to 2016); June surface chlorophyll 0.15 to 4 mg/m^3 in most years but 16 to 28 in 2017 and 2022. Satellite colour follows: June to September is the darkest-green, clearest season (B3 0.021), winter the brightest green (B3 0.036). The bench date (21 June) usually falls in the clear phase, but one of the three natural-salinity Junes on record was a bloom.

**IOP sets** ([`iop_sets.json`](iop_sets.json), forward model [`tools/lake_iops.py`](tools/lake_iops.py), every number with its source or UNVERIFIED and a plan). The model reuses `ocean`'s reference bio-optics (Pope and Fry water, Bricaud 1998 phytoplankton, Morel and Maritorena 2001 particles, Gordon 1988) and adds: brine water backscatter bb_w(S) = bb_pw (1 + 0.30 S / 37) (Morel 1974's 1.30 at S 35 to 39, extrapolated linearly after Zhang et al. 2009: UNVERIFIED above 40 g/kg; x2.2 at 150 g/kg); salt in absorption neglected (Pegau et al. 1997: about 0.002 /m at 150 g/kg); CDOM slope 0.014 (Bricaud et al. 1981); minerals from Babin et al. 2003 (a*(443) 0.041 m^2/g, bb*(555) 0.0093 m^2/g); above-surface Rrs with 0.52 (1.34 / n)^2 for n = 1.361 (UNVERIFIED; OSOAA with `SEA.Ind 1.361` can check it); band Rrs over the OLI spectral response.

| Set | Provenance | chl (mg/m^3) | a_g(440) (1/m) | minerals (g/m^3) | n | Model Rrs B2 / B3 / B4 | Model Secchi (m) | Check |
|---|---|---|---|---|---|---|---|---|
| `gsl_open` (15%, June) | analogue: south arm at 13 to 17%; CDOM, minerals and bloom backscatter (0.00247 m^2/mg) fitted on odd years | 1.1 (measured June median of years) | 0.39 (fitted) | 10.4 (fitted) | 1.361 | 0.0109 / 0.0184 / 0.0095 | 1.36 | June Secchi measured 3.0 m: model too turbid |
| `gsl_delta_brackish` | UNVERIFIED placeholders | 10 | 1.5 | 15 | 1.337 | 0.0065 / 0.0133 / 0.0112 | 0.81 | none yet |
| `utah_lake_turbid_today` | measured today, NOT the Natural Present (provenance flag) | 17.7 | 1.35 (DOC 6.8 mg/L x 0.2, UNVERIFIED) | 40 (TSS 48) | 1.333 | 0.0114 / 0.0225 / 0.0225 | 0.42 | measured Secchi 0.25 m (3,307 readings): model 1.7x too clear |
| `utah_lake_clear_natural` | reconstructed, UNVERIFIED | 3 | 1.0 | 3 | 1.333 | 0.0029 / 0.0056 / 0.0032 | 2.15 | none (historical "clear" only) |
| `alpine_tarn` | UNVERIFIED placeholders | 0.5 | 0.15 | 0.3 | 1.333 | 0.0026 / 0.0026 / 0.0006 | 7.7 | plan: Landsat over Lake Blanche and Red Pine Lake |

**First measurement of `lakes.colour_err`** ([`tools/colour_err.py`](tools/colour_err.py), CPU forward model at nadir; the render comes with the `water.surface` pass). Calibration on odd years (2015, 2021, 2023: 41 scenes), scores on even years (2014, 2016, 2020, 2022: 41 scenes). Attempts in [`experiments.jsonl`](experiments.jsonl).

| Variant | June, all 9 scenes (B2 / B3 / B4) | June held out (2022, 5 scenes) | Per scene, held out, median abs. error |
|---|---|---|---|
| Brine Case-1 prior (no fit) | -68 / -89 / -95% | -68 / -92 / -97% | 58 / 84 / 91% |
| + CDOM and minerals (2 fitted) | -17 / -21 / +1% (includes training years) | -18 / -44 / -43% | 22 / 30 / 39% |
| + bloom backscatter (3 fitted, kept) | -23 / -27 / -8% | -24 / -48 / -48% | 24 / 27 / 31% |

**Verdict: target (<= 25% per band) not met.** The physics fit is fair per scene (about 25 to 30%), but the June reference is bimodal and one IOP set cannot sit near both modes: in the clear years the kept set matches B3 within 2% while its red is 2.2x too bright and its Secchi depth half the measured one; in the 2022 bloom it is 40 to 50% too dark in green and red. Next steps, in order: (1) decide what June state the Natural Present lake is in (lead decision below); (2) chlorophyll-dependent non-algal load (the fit puts a constant 10 g/m^3 of minerals into clear water, which the Secchi data contradict); (3) a measured Dunaliella absorption spectrum instead of Bricaud 1998; (4) brine scattering from Zhang et al.'s full model.

## Implementation (water-lakes-0003, 2026-12-12)

Crate `stw-water-lakes` (`layers/water-lakes`). Region build `water-build` (CPU, about 55 s per month) and the GPU pass `pass::Lakes`, which fills the shared `water.surface` slot in `apps/stw` (ocean-0005, lakes part).

- **Region** (`$STW_DATA/derived/water-lakes/v1/mMM/`, about 80 MB per month, months 01, 06, 10 built): 39.95 to 42.05 N, 113.85 to 111.55 W at 1/1200 deg (2,816 x 2,560 texels, padded to multiples of 256 so the pyramid keeps area exactly), each texel from 3 x 3 terrain level-19 samples. Layers: body id (u8), coverage (u8), signed shore distance (i16, 10 m units), fetch for 16 wind directions (u16, 4 m units, half resolution), body table `region.json`.
- **Great Salt Lake level**: Decision 1's 4,207.0 ft NGVD29 plus the 1991 to 2020 monthly anomaly, converted per 0.05 deg cell (`tools/level_grid.py`): ft US survey to m, VERTCON (+0.93 to +0.99 m over the lake), GEOID18 (-19.4 to -13.6 m over the box), NAD83(2011) to ITRF2014 at 2020.0 (-0.62 to -0.72 m). The ellipsoidal level varies 1,263.2 to 1,269.4 m across the box, so it is a bilinear grid, not a constant. The lake is a flood fill from four seeds (Gilbert, Gunnison, Farmington, Bear River Bay; seed depths 5.9, 8.0, 5.4, 3.1 m): one undivided lake, no causeway split.
- **Utah Lake** (318 km2) and **tarns** use the DEM-flattened water level plus 0.15 / 0.05 m (no natural level sourced yet; flagged in `provenance`). Tarns: flat-lidar detection (level 22, 4 m steps, 3 x 3 range < 2 cm, >= 1,000 m2) within 5 km of Broads Fork Twin Peaks found 3, all at bearing about 65 deg: 18,848 m2 at 2.98 km (40.6058 N 111.6930 W, level 2,684.6 m ellipsoidal; Lake Blanche by size), 6,160 m2 at 2.69 km, 5,856 m2 at 2.53 km. Red Pine and White Pine lakes were not found within 5 km.
- **Pass** (`shaders/lakes.slang`): one full-screen raster draw after `atmosphere.sky`, before `atmosphere.composite`, blended over `color.hdr` by water fraction (rod channel alpha kept). Per pixel: geodetic position from `vis.depth`; body id from the dominant-id mip at the footprint; level from the grid + month anomaly; fine bands (< 20 m footprint) test level against the bed height per pixel, coarse bands (> 80 m) use area-mean coverage, smoothstep between (Decision 2). Shading uses the shared ocean module: Cox-Munk slope variance from wind with three octaves of footprint-prefiltered gust noise, `water_brdf_glint` with `sun_radiance` x `light.sun_vis`, sky reflection with Bruneton 2010 mean Fresnel at the mirror direction, and Lee 1999 upwelling (`water_upwelling_rrs`) from the band-averaged IOP sets (`iop_spectra.json`) with depth from the bed (or shore distance x bed slope where the DEM has flattened water).
- **CLI**: on by default in `apps/stw` and `bench` (world month from `--utc`, nearest built month); `--no-lakes` turns it off; `STW_LAKES_DEBUG=1` paints the water fraction magenta. A/B stills: `tools/lake_shots.sh`.
- **Known gaps (next tasks)**: wind is a constant 4 m/s from the NW (`LAKE_WIND10`) until `wind` or ERA5 is wired; no explicit waves or animation beyond gust drift (water-lakes-0005); sky reflection is unblurred and has no terrain in it (water-lakes-0006); no ponds or marsh (0007); ocean body 0 is not in the pass, so ocean-0005's orbital-glint acceptance is not met by this step; the GSL bed under DEM-flattened water is synthesized; Bear River Bay shows DEM dike rectangles (un-humaning is data-pipeline's).

## Colour per body (water-lakes-0009, 2026-12-12)

- **Engine channels follow the land's convention.** `band_optics` returns OLI-band Rrs as R, G, B = B4, B3, B2 (`iop_spectra.json` `rrs_rgb_oli`, `k_rgb_oli`), the convention of terrain's measured albedo (ADR 0016: 630 / 550 / 445 nm as linear Rec.709), so a lake reads the satellite colour the same way the shore beside it does. Before, the lake used the ocean's colorimetric Rec.709 integration (`stw_ocean::bio::band_effective`). On the fitted spectra, colorimetric over band-as-channel is 1.20 to 1.44 in red and 0.59 to 0.80 in blue (GSL 1.20 / 1.07 / 0.80). Most of the old grey look came from the earlier IOP sets (and the clear Utah set), not from the convention: an earlier note here said "up to 3x in red", which compared the old set against the reference and mixed model error in (corrected 2026-12-12). One convention for all measured reflectance: Proposed ADR 0034.
- **Utah Lake uses `utah_lake_turbid_today`** (lead decision 2026-12-12: render the lake as measured), fitted to HLS v2.0 June 2020 to 2022 (`tools/lake_hls.py`, 24 scenes, open-water box 40.17 to 40.27 N, 111.86 to 111.76 W; per-granule results in `$STW_DATA/derived/water-lakes/hls/june.jsonl`): Rrs B2 / B3 / B4 0.038 / 0.054 / 0.036. Fit (`tools/fit_colour.py`): minerals 56.5 g/m3 (measured TSS median 48), CDOM 0.21 /m, mineral absorption 0.011 m2/g (Babin 2003 default 0.041 cannot match the blue: the seston is largely calcite, UNVERIFIED). Independent check: model Secchi 0.30 m vs measured 0.25 (p75 0.30). This is today's human-altered turbidity (carp, no macrophytes), not the reconstructed clear state (`utah_lake_clear_natural`, kept in `iop_sets.json`); whether the natural lake was much clearer is open (Open questions).
- **GSL `gsl_open` refitted** (c_min 3.65 g/m3, a_g440 0.039 /m) to the June Landsat scenes at natural salinity of 2015 and 2021 (the clear, grazed state, which HLS June 2020 to 2022 over Gilbert Bay matches within 12% in B2 and B3). The 2022 bloom June is not represented; a bimodal June (clear or bloom) needs a state switch, not one set.
- **Scoring on the render** (`tools/colour_render.py`): nadir stills of open water, the model arm against arms where the water is painted as a Lambertian surface of the measured reflectance at 0.8, 1.0 and 1.25 times under the same irradiance, all through the same atmosphere, fixed exposure and tone curve; the model's display code interpolated between the reference arms gives model / measured radiance per channel. Debug hooks: `STW_LAKES_DEBUG=2` with `STW_LAKES_REF="R,G,B[,scale]"`, and `STW_LAKES_WIND="E,N"`.

## Wind and slope variance (water-lakes-0005 step A, 2026-12-12)

- **Wind is a June hourly climatology per lake** (`wind_june.json`, `tools/wind_clim.py`; raw responses in `$STW_DATA/raw/lakes/wind/`), picked by the world's UTC hour (MDT = UTC-6) and interpolated between hours. Great Salt Lake: ERA5 10 m wind at the lake cell 41.0 N 112.5 W, June 1991 to 2020, median 2.6 to 3.9 m/s by hour (2.6 m/s at the 12:00 MDT overpass; IQR 1.6 to 4.0). Utah Lake: measured at Provo (KPVU, NOAA ISD), June 2006 to 2020, 2.1 to 4.6 m/s with westerly afternoons; its ERA5 cell is mostly shore and reads 0.4 to 0.9x the station, so it is not used. Tarns: ERA5 mountain cell (40.5 N 111.75 W), 1.5 to 3.0 m/s, UNVERIFIED for sheltered cirques. Medians, not a sampled day: a typical June day. ERA5 over the GSL vs KSLC on land: 0.64 to 1.25x by hour (KSLC sees the afternoon NW lake breeze at 4.6 m/s; ERA5's lake cell is weaker and more northerly). Other months reuse June (UNVERIFIED): extending the table is a rerun with other months.
- **Fetch-limited slope variance**: Cox-Munk's total times the Elfouhaily et al. 1997 spectrum's mean square slope at the fetch's inverse wave age (Kahma and Calkoen 1992, Elfouhaily eq. 37) over the fully developed one. At 2.6 m/s: 0.64 at 1 km fetch, 0.84 at 10 km, 0.96 at 50 km. Per body, the median fetch along the wind over the body's texels (v1; per-pixel fetch, the calm band near an upwind shore, is step B). At 18 UTC: GSL factor 0.89, Utah Lake 0.77, tarns 0.49.
- **`lakes.colour_err` at the overpass, live render** (model / measured, R G B): Utah Lake 1.09 / 1.05 / 1.17 **pass** (constant 4 m/s was 1.31 / 1.20 / 1.37). GSL vs the clear June state 2.03 / 1.15 / 1.35 **fail** (was 3.93 / 1.48 / 1.76); fully slick Cox-Munk at the reference days' ERA5 wind (2.6 and 3.0 m/s on 2015-06-15 and 06-22) still gives red 1.64. **The test is confounded for absolute glint:** the Landsat L2 reference has a negative median NIR Rrs (B5 -0.0017 /sr), which clear water plus glint cannot have, so LaSRC over-subtracts by at least that much, and glint (spectrally flat) cannot be separated from that bias in red. Even assuming red is biased as much as NIR, the model's glint at the reference wind is about 3.7x what the red band allows, so the GSL surface does look smoother than clean Cox-Munk (candidates: brine viscosity damping short waves, natural films, ERA5 wind bias at the lake). No calibration factor is applied: a top-of-atmosphere test (ocean-0006's OSOAA reference or Sentinel-2 L1C over Gilbert Bay with the ERA5 wind of each scene) has to separate glint from the correction bias first.
- **Hypersaline damping, tested (2026-12-12, lead hypothesis): not applied.** No published slope, glint or short-wave spectrum measurements were found for hypersaline lakes (searched Dead Sea and GSL; the Dead Sea's wind, wave and current studies, e.g. "Fluid Mechanics of the Dead Sea", report heights and turbulent viscosity, not slopes). Brine viscosity at 20 C (CRC, Wikipedia NaCl data page): 1.317 mPa s at 14 wt%, 1.388 at 16 wt%, 1.002 fresh, so the natural 15% lake is about 1.35x dynamic and 1.22x kinematic viscosity (density 1.11); "2x" applies only near saturation (today's north arm). A capillary cutoff from wind input = viscous decay scales about as nu^(-2/3), so 1.22x moves it down 1.14x. Applied to the Elfouhaily spectrum: at 2.6 m/s the spectrum holds no measurable slope variance above 500 rad/m (u* below the minimum phase speed), so the cutoff changes mean square slope by under 0.1% (15% brine) and under 0.6% even at 2x viscosity; at 10 m/s by up to 3% (15%) and 11% (2x). Viscosity cannot explain a 2x smoother surface at overpass winds. Natural films remain possible: brine shrimp cyst slicks are documented on the GSL (UGS OFR-485; peaks April to May and October to November in a satellite study), but no slope measurement exists; water-lakes-0010 (TOA glint over Gilbert Bay) is the test.
- Scoring hooks: `STW_LAKES_WIND="E,N"`, `STW_LAKES_SURFACTANT`, `STW_LAKES_MSS_SCALE` override every body; `ARMS` in `tools/colour_render.py` adds model arms.

## Explicit waves, CPU reference (water-lakes-0005 step B.1, 2026-12-12)

- **Home:** `src/waves.rs` in this crate. The ocean README puts the wave machinery in the shared `water_surface` module, but the ocean's explicit waves are deferred (ocean-0008), so lakes build it here and it moves when the ocean needs it (no cross-layer change now).
- **Spectrum (f64):** Elfouhaily et al. 1997 long-wave shape B_l (a JONSWAP peak with its high-frequency rolloff) plus its short-wave B_h at the same inverse wave age; Hasselmann et al. 1980 spreading cos^2s(theta/2); TMA depth factor (Bouws et al. 1985) on the frequency spectrum. **Fitted to the Hasselmann et al. 1973 fetch laws**, not taken from Elfouhaily's own Kahma-Calkoen laws: the peak wavenumber is solved so the *frequency* spectrum peaks at 3.5 chi^-0.33 g/U (B_l's k-spectrum peaks about 5% above the frequency peak), and the B_l amplitude so the variance equals 1.6e-7 chi U^4/g^2. Why: Kahma-Calkoen's energy law gives Hs 1.33x JONSWAP's at chi = 392 (5 m/s, 1 km), and JONSWAP's own mean alpha and fp give about 22% more energy than its energy law. Deep-water laws; depth enters only through TMA.
- **Slope budget (ocean Decision 4 amendment):** the spectrum's mean square slope differs from the lake total (Cox-Munk x step A's fetch factor), and is more isotropic at high k than Cox-Munk (Hasselmann spreading broadens there). So short-wave energy is reweighted by 1 + r(k)(du cos^2 theta + dc sin^2 theta), r a smoothstep in ln k from 1.5 k_p to 3 k_p, with (du, dc) solved (2x2 linear) so the whole spectrum's slope variance along and across the wind equals the lake total. The peak is untouched (Hs moves under 2%). The spectrum's slope variance below 2 k_p is under the total in every case measured (2 to 15 m/s, 1 to 50 km), so du, dc > -1 always (most extreme: du -0.92 at 2 m/s, 1 km). The resolved share at a footprint is then the reweighted spectrum's own slope variance below k_cut, and the BRDF residual is total minus that, never negative by construction.
- **Synthesis:** three 256^2 cascades (Tessendorf 2001), L0 = 16 peak wavelengths, ratios 7.31 and 7.97 (GSL 10 m/s, 50 km: 578 / 79 / 9.9 m; 5 m/s, 1 km: 27 / 3.7 / 0.47 m). Cascade c keeps |k| from the previous cascade's boundary to half its own Nyquist (the last to its Nyquist), so a band edge sits at 8.75 fundamentals of the next cascade. Each mode is one wave of fixed amplitude sqrt(2 Psi dk^2) (the spectrum's energy exactly; a Rayleigh draw would add about 7% Hs noise from the few peak modes) with a phase from `procgen-core` `seed4([mx, my, cascade, body], "WAVE")` (bit-identical). Dispersion quantized to omega0 = 2 pi / 2,048 s; the phase of mode n is ((n x secs) mod 2,048 + n x frac) / 2,048 cycles with t mod 2,048 s reduced from integer SimTime microseconds, so the field is exact at any date and repeats every 2,048 s (unit test `time_reduction_exact`; rerun determinism `field_is_deterministic`).
- **Measured:** `lakes.wave_stats_err` 2.8% (Hs low by 1.5 to 2.8%: bilinear sampling and the budget reweighting; Tp within 0.7%), `water.mss_vs_coxmunk` 1.5% worst component (table in Metrics). Runtime of the full check: 290 s on 4 threads (`wave-stats`; `--quick` 23 s).
- **Not yet:** GPU cascades (`water.waves`), per-pixel fetch, `lod_radiance_delta`, shallow-water fetch laws (TMA reduces energy but the peak still follows the deep-water law), the engine's wave time from a real `SimTime` (the app has no SimTime yet; it passes accumulated world seconds).

## Explicit waves on the GPU (water-lakes-0005 step B.2, 2026-12-12)

- **`water.waves`** (`src/wave_pass.rs`, `shaders/waves.slang`, timing group `water.waves`): the CPU field's modes (h0 and quantized frequency index, 3 MB) are uploaded when the active body or its hourly wind changes; per frame two compute dispatches (rows: spectrum at t and a 256-point shared-memory FFT; columns: FFT into a 256 x 256 x 3 `Rgba16Float` slope array). The two real slope fields share one complex transform (Hermitian spectrum, Z = Hh (i kx - ky)). Only the nearest body within 17 km gets waves; otherwise the pass records nothing. CPU vs GPU slopes (test `waves_gpu`, llvmpipe): relative rms error 4.1e-4 in every cascade at t = 2,041 s into the period (f16 storage is the floor).
- **In `water.surface`:** each cascade's slope is added with weight w_c = 1 - smoothstep(shortest/4, shortest/2, footprint), so no cascade is sampled once its shortest waves are under 2 px (ADR 0010); the BRDF keeps total minus sum w_c^2 var_c (per component; the zero-mean gust modulation now acts on that residual only). Glint and sky reflection use the tilted normal.
- **Sky reflection (both paths) changed:** a 3 x 3 Gauss-Hermite quadrature of facet Fresnel x sky radiance in each facet's mirror direction over the unresolved slopes, each facet weighted by its visible projected area. Found while doing it: the old Bruneton mean-Fresnel fit had lost its 0.02 + 0.98 x form and returned 0 at normal incidence, so near-nadir lake pixels had no sky reflection at all. Overpass `lakes.colour_err` after the change (live, L40S): Utah 1.08 / 1.04 / 1.17 (pass, was 1.09 / 1.05 / 1.17), GSL clear 2.07 / 1.15 / 1.38 (fail, was 2.03 / 1.15 / 1.35); calm arms Utah 0.995 / 0.986 / 1.098, GSL clear 1.19 / 0.99 / 1.19.
- **Visibility weight:** one normal per pixel samples facets by area; the eye sees them by projected area. The explicit pixel is weighted by max(v.n, v.z / 4) / (n.z v.z) over its quadrature mean for the resolved slopes (the floor keeps faces turned away dim rather than black). Without it the explicit lake was 12% brighter than the statistical one (GSL, eye height); with an unfloored weight the bands agreed within 7% but crests showed black pixels.
- **Field rebuild off the render thread (step B.3):** the wave field (spectrum fit, slope budget, 3 x 256^2 complex amplitudes, about 82 ms on the pod CPU) is built on a worker thread when (body, month, tenth of an hour) changes; the render thread keeps drawing the previous field of the same body until the new mode table arrives (one 3 x 256^2 x 16 B upload), and draws the statistical surface on a body change until then. Worst frame through 20 forced rebuilds (`STW_LAKES_WAVES_REBUILD=30`, `tools/wave_rebuild_timing.sh`, 600 frames 1920x1080 Gilbert Bay, L40S): frame CPU p99 3.07 ms, max 4.05 ms vs 3.08 / 6.86 ms with no rebuilds, i.e. no hitch measurable above run noise. Before (synchronous): 50 to 100 ms on the frame that rebuilt.
- **`lod-pair-gsl` (step B.3):** `bench/scenes/lakes/lod-pair-gsl/scene.toml`, `tools/lod_pair.py render|score`. Result in the metrics table; gallery `lakes-0005b-lod-pair-gsl.jpg`.
- Filed water-lakes-0011 (Utah Lake bed above level, green patches).
- **Visible-area averaging fixed (step C).** The eye-height lod-pair case (bench scene, two sets) exposed three errors at grazing view, found with a CPU model of both paths (`tools/vis_quadrature.py`): (1) the explicit pixel's normalizer, the 3 x 3 Gauss-Hermite mean of the visible-area weight, was up to 26% low below 1 deg elevation; it is now closed form, 1/4 + 3/4 Phi(3/(4a)) + a phi(3/(4a)) with a = sigma |v_h| / v.z (0.2% vs Monte Carlo). (2) the statistical path's 3 x 3 nodes were up to 33% off; it now uses a 4-node Gauss rule for the weight max(1 - a z, 1/4) phi(z) itself along the view azimuth (33-step table over log2(1 + a)) times 2 nodes across: within 4% of Monte Carlo at 0.03 to 40 deg, 8 sky lookups instead of 9. (3) one sampled normal per pixel cannot stand for the visible facets once a > 1.5: those cascades now fade into the statistical path (a from 1.5 to 3), and the footprint fade uses the geometric mean of the pixel's axes on the water, foot / sqrt(v.z) (the long axis alone erased all ripples past 40 m). Also: the residual subtracts the slope variance the shader actually sees through bilinear lookups (`WaveField::sampled_slope_var`, 1 - (1 - cos k dx)/3 per axis, tested against sampling the CPU grid to 3%; cascade 2 keeps 73%), and the gust modulation scales resolved and residual variance alike (the far view can only modulate the total). Measurement fix: one exposure clipped 25 to 32% of the glint pixels, which hid the explicit arm's sparkle energy and flipped the sign of the to-sun deltas; the scene now merges a second exposure 5 EV shorter. Debug views `STW_LAKES_DEBUG=3/4/5` show glint, sky reflection or upwelling alone.
- **Measured from the GPU, not from stills (step C review).** `STW_LAKES_TERMS=WxH,DIR` makes the lakes pass write each pixel's glint, sky reflection and upwelling radiance (linear float, before exposure, after the visible-area weight) to a buffer, read back and averaged over every frame of the run into `DIR/terms_WxH.f32`; `tools/lod_pair.py` scores from it. The stills-based score had two errors: 8-bit clipping of glint, and inverting the StandIn curve on `--stand` stills, which use the DoRF response. With the dump, the remaining near-field gap is the sky reflection: 5 to 13% low with explicit waves at 10 to 80 m, upwelling 2 to 8% high, as the CPU model of the nested path (explicit normal, then the residual rule in its tilted frame) predicted (-5 to -8%). Fixed in step D (below).
- **Exact composition of explicit and residual slopes (step D).** The sky reflection and upwelling now average over total slopes, explicit plus residual, in the local frame (no tilted frame). Along the view azimuth the visible-area weight is max(c0 - a z, 1/4) with c0 = 1 - k u_e (u_e the explicit slope along the view, k = |v_h| / v.z) and a = k sigma_residual, which splits exactly into a floor and a ramp, 1/4 + a max(z* - z, 0) with z* = (c0 - 1/4) / a, mean 1/4 + (c0 - 1/4) Phi(z*) + a phi(z*). The floor takes 3 Gauss-Hermite nodes, the ramp a 4-node Gauss rule tabulated over z* alone (33 steps from -6 to 10, the same 66-float4 buffer that held the step C table), times 2 nodes across: 14 sky lookups instead of 8. The pixel is weighted by that mean over the mean for all slopes (resolved plus residual), which averages exactly over pixels (law of total expectation). The statistical path is the case u_e = 0. CPU model (`tools/vis_quadrature.py`): within 0.8% of Monte Carlo with explicit waves at 0.03 to 40 deg elevation (step C nesting: -2 to -8%), 4.7% worst without (step C table: 4.0%). Live (eye set, float dump): sky reflection at 5 to 80 m now within -1.6 to +3.1% of the statistical view (step C: -5 to -13%), upwelling within +-1.2% (+2 to +8%). The glint kept the step C weight at first (fixed in step E, Log) and was then the largest near-field term: +48 to +52% at 5 to 80 m in the 60 deg sun, 10 m/s, toward-the-sun case, which the sky deficit used to partly cancel (5 to 40 m diagnostic +8.1% before, +12.9% now). Cost: `water` p99 0.250 ms at the Gilbert Bay eye view (0.184 before; L40S, exclusive, 1920x1080, 600 frames, all 44 clock samples P0 at 2,490 MHz or more), under the 0.4 ms `pass.water` line; owner view 0.027 ms.
- **Performance trap:** the Gauss-rule table as a `static const` array indexed dynamically made the lakes pass 21.7 ms full screen (it was copied into every invocation); as a storage buffer, `water` p99 is 0.184 ms at the Gilbert Bay eye view (0.186 before step C). Never index a large `static const` array dynamically in Slang shaders here.
- **Per-pixel fetch (step C).** A half-resolution R8 map (x 2) of the fetch-limited slope variance factor at each texel's effective fetch along its lake's wind over the median of that factor over the lake, with area-mean mips, sampled at the coverage footprint. Effective fetch: the cos^2-weighted mean over 5 rays within 45 deg of the wind (Saville et al. 1962, Shore Protection Manual), then a 540 m Gaussian over water only: with one ray per texel, every dry speck in the bed raster cast a straight calm lane tens of km long across the Great Salt Lake (review). Residual lane contrast on a cross-lake transect: rms 0.3%, max 2% of the slope variance. Built at load for 18 UTC and then on a worker thread whenever the body table's wind changes (every 6 world minutes); `STW_LAKES_FETCH_PX=0` turns it off. It scales the whole slope variance like the gusts, the explicit slopes by its square root (the cascades are still built for the median fetch, so the spectrum shape does not change near shore). June 18 UTC: Great Salt Lake p5 / p50 / p95 0.75 / 1.00 / 1.06, Utah Lake 0.78 / 1.00 / 1.08 (test `fetch_ratio_median_is_one`; gallery `lakes-0005c-fetch-ratio-map-v2.png`; v1 shows the lanes). Timing with the map (L40S, exclusive, 1920x1080, 600 frames): `water` p99 0.184 ms and `water.waves` 0.014 ms at the Gilbert Bay eye view (all clock samples P0 at 2,505 MHz or more); at the owner's Valley View view `water` 0.028 ms, `water.waves` 0.0001 ms (no lake within 17 km; 98 of 126 clock samples at P0, the rest during load).
- **Not yet:** fetch-dependent spectrum shape near shore; displacement (the lake pass shades the terrain depth buffer, there is no water geometry, so waves are normals only); the app's wave time is accumulated world seconds, not a `SimTime`.
- Seen in the Utah Lake renders, not caused here: flat green land patches inside the lake (the bed, flattened DEM water, pokes above the level). Present with waves off too.

## Reference material for evaluation

- Wurtsbaugh, Miller, Null, DeRose, Wilcock, Hahnenberger, Howe and Moore, "Decline of the world's saline lakes", Nature Geoscience 10, 816-821, 2017, doi:10.1038/ngeo3052 (full text: https://research.fs.usda.gov/treesearch/55579).
- Arnow, "Water-level and water-quality changes in Great Salt Lake, Utah, 1847-1983", USGS Circular 913, 1984: https://pubs.usgs.gov/publication/cir913 (salinity versus level before the causeway, area and volume at 4,200 ft, historic levels).
- USGS NWIS daily lake levels, sites 10010000 (Saltair) and 10010100 (Saline): https://waterdata.usgs.gov/nwis/uv?site_no=10010000 . USGS half-meter topobathymetric elevation model and elevation-area-volume tables for Great Salt Lake, 2002-2016 (NAVD88, public domain): https://www.usgs.gov/data/half-meter-topobathymetric-elevation-model-and-elevation-area-volume-tables-great-salt-lake ; USGS Great Salt Lake elevation datum corrections: https://www.usgs.gov/media/files/great-salt-lake-elevation-datum-corrections
- Utah Geological Survey, "A Lake Divided: A History of the Southern Pacific Railroad Causeway and Its Effect on Great Salt Lake": https://geology.utah.gov/map-pub/survey-notes/a-lake-divided-a-history-of-the-sprr-causeway-and-its-effects/
- Belovsky et al., "The Great Salt Lake Ecosystem (Utah, USA): long term data and a structural equation approach", Ecosphere 2(3), 2011 (algae and brine shrimp seasonality).
- Utah DEQ Utah Lake water quality study documents (historical clear-water state): https://documents.deq.utah.gov ; Utah Legislature interim report 2026 (Secchi 0.25 m in 2022): https://le.utah.gov/interim/2026/pdf/00000065.pdf
- Hasselmann et al. 1973 (JONSWAP fetch laws); Bouws et al. 1985 (TMA); Cox and Munk 1954; Elfouhaily et al. 1997; Bruneton, Neyret and Holzschuch 2010; Tessendorf 2001: full citations in the [ocean spec](../ocean/README.md#reference-material-for-evaluation).
- Lee, Carder, Mobley, Steward and Patch 1999, Appl. Opt. 38 (shallow-water reflectance with bottom); Mobley, "Light and Water" (1994).
- Data for evaluation and inputs: Landsat 8/9 Collection 2 Level-2 (public domain, evaluation only); USFWS National Wetlands Inventory (public domain; its `h` diked/impounded and `x` excavated modifiers identify human wetlands to drop); USGS 3DHP / NHDPlus HR waterbodies (public domain; reservoir feature codes dropped); HydroLAKES (CC BY 4.0 per HydroSHEDS, UNVERIFIED for the version) for global natural lakes at B0.

## Open questions

1. **ADR 0004 amendment.** 4,207.0 ft NGVD29 (1,282.3 m) annual mean plus the measured seasonal cycle, one undivided lake, salinity about 15%. Proposed amendment appended to ADR 0004; needs human acceptance because `terrain`, `soil`, `ecology` and `data-pipeline` all read the shoreline.
2. **Datum offset at the lake.** NGVD29 to NAVD88 at the Great Salt Lake was not confirmed here (USGS datum-corrections file and VERTCON in water-lakes-0002). A 1 ft error is a shoreline error of hundreds of metres to kilometres.
3. **Reflections.** Calm lakes and tarns mirror the Wasatch; screen-space reflection fails exactly there (the mirrored ridgeline is above the top of the screen). Proposal to `lighting-gi`: screen-space reflection for near content plus a low-resolution horizon panorama (terrain and sky around the water level, refreshed over several frames) as the fallback, exposed as `reflect_radiance(pos, dir, roughness)`. Its cost belongs to `lighting-gi`'s line, not `pass.water`; needs that layer's agreement (a contract request, not yet made).
4. **Will The Dive actually show the glint?** "The Great Salt Lake glints" happens only if the sun, the lake and the camera line up (specular geometry within the glint lobe, about 11 deg rms facet tilt at 7 m/s). At noon on 21 June the sun is about 72 deg high at 41 N, so the specular point lies about h tan 18 deg south of the camera's nadir (16 km from 50 km altitude); a camera looking east toward the Wasatch at a shallow angle sees no glint at all. The golden path's time of day and heading belong to `flight-camera` and `bench`; request: choose them so the lake crosses the glint lobe during the B1 segment.
5. **Cox-Munk on lakes and brine.** Cox-Munk slope statistics were measured on the open ocean. Short fetch (a pond) and brine (viscosity about 1.3x, density 1.11) may change mean square slope at a given wind. No measurement found; M2 uses Cox-Munk with the fetch-limited spectrum capped by it. A measurement path: glint photographs or Landsat/Sentinel-2 glint over the Great Salt Lake at known ERA5 winds.
6. **Utah Lake's natural state.** Natural level before the outlet dam and the natural clarity (clear, macrophyte-rich per DEQ, against today's 0.25 m Secchi depth) need a source for numbers. Default: today's mean level and a clear-water IOP set with a provenance flag.
7. **Ice on 21 June.** Whether tarns near 2,700 m still carry ice on the bench date: needs SNOTEL or Landsat evidence; `snow-ice` owns the ice itself and reads `ice_mode`.
8. **Reservoirs and drained lakes on the B1 approach.** Lake Powell (about 400 km SE) and Lake Mead are reservoirs and must not exist; Glen Canyon's pre-dam terrain must come from historical maps or reservoir bathymetry. Sevier Lake (dry today because of irrigation) and Owens Lake (drained for Los Angeles) should hold water. Task water-lakes-0008 (pipeline-side work).
9. **Dynamic level.** The level is static per build plus the seasonal cycle. A water-balance simulation (climate-driven multi-year swings) would be a replayable simulation under ADR 0007/0008 and belongs to `time-slider` or a later task.
10. **Colour convention for water vs land.** The ocean integrates Rrs spectra over Rec.709 colour matching (colorimetric); terrain uses satellite bands as channels (ADR 0016); lakes follow terrain for now (water-lakes-0009). Over water they differ by 1.2 to 1.45x in red and 0.6 to 0.8x in blue. Proposed ADR 0034: colorimetric as the reference, with a measured band-to-colorimetric conversion for terrain.
11. **Utah Lake's natural colour.** The engine now draws today's measured turbid lake (lead decision). The Natural Present question (how clear was it before carp, 1880s) stays open; `utah_lake_clear_natural` is a reconstruction without a measurement.

## Log

- 2026-12-10: spec written (claude-agent-water). Decisions: Great Salt Lake at 4,207.0 ft NGVD29 (1,282.3 m; Wurtsbaugh et al. 2017 natural mean) with the measured 1991 to 2020 seasonal cycle (+0.88 ft May, -0.86 ft November; 4,207.8 ft on 21 June), one undivided lake at about 15% salinity, no pink north arm; the measured 1991 to 2020 mean (4,197.2 ft, computed here from USGS daily values) rejected as human-depleted. Water surface is a level in the bed's own vertical datum; shoreline from the terrain intersection at fine bands and from coverage pages at coarse bands. Wind drives roughness, fetch-limited waves, gust patches and slicks through the shared slope budget. Shares the `water.surface` pass and `pass.water` 0.4 ms with `ocean`. ADR 0004 amendment proposed. Tasks water-lakes-0002 to 0008. M0 to M1.
- 2026-12-11: water-lakes-0004 (claude-agent-waterref). Natural-salinity colour reference built: 64 USGS sampling dates at 13 to 17 wt% (2013 to 2024), 82 Landsat 8/9 C2 L2 scenes (9 in June) over three fixed Gilbert Bay boxes, Rrs tables in `bench/refs/public/lakes/`. IOP sets for the open lake, delta bays, Utah Lake (turbid today, flagged; clear natural, reconstructed) and tarns in `iop_sets.json`. First `lakes.colour_err`: FAIL, June -23 / -27 / -8% (all scenes), -24 / -48 / -48% (held-out 2022 bloom); per scene 24 / 27 / 31% held out. Found: the June south arm is bimodal (grazed clear or bloom); Gilbert Bay is 3 to 20x brighter than Case-1 water at the same chlorophyll; Secchi 3 m in June vs 0.5 to 0.8 m in winter. Maturity unchanged (M1).
- 2026-12-12: water-lakes-0003 with ocean-0005 (lakes part) (claude-agent-lakes). Region build (body, coverage pyramid, shore distance, fetch), GSL level through VERTCON + GEOID18 + ITRF2014 per cell, Utah Lake and 3 lidar tarns, GPU `water.surface` pass in `apps/stw` and `bench`. Live engine on the L40S: lakes render from orbit to the bench; `pass.water` p99 0.034 ms of 0.4; orbit_shots_check passes. Coverage pyramid within 1 u8 step and 0.1% area. Found: the GSL's ellipsoidal level varies 6.2 m across the region (geoid slope), so a constant level would flood or strand kilometres of flat margin. M1 to M2.
- 2026-12-12: water-lakes-0009 (claude-agent-lakes, lead request). Measured June colour per body: HLS v2.0 over Utah Lake (24 + 9 scenes) and Gilbert Bay; Utah Lake now `utah_lake_turbid_today` fitted to HLS (held-out 2023 within 10%), GSL refitted to the clear June state; engine channels moved to the land's OLI-band convention. `lakes.colour_err` measured on the live render for the first time: body colour passes (Utah 1.01 / 1.00 / 1.10, GSL clear 1.15 / 1.00 / 1.16); at the 4 m/s placeholder wind the glint fails it (Utah up to 1.37, GSL red 3.9x), handed to water-lakes-0005. Found: the ocean's colorimetric band integration and terrain's band-as-channel albedo disagree over water (measured later the same day: 1.2 to 1.45x in red, 0.6 to 0.8x in blue; the first "3x" was wrong, see ADR 0034).
- 2026-12-12: water-lakes-0005 step A (claude-agent-lakes). Wind from a sourced June hourly climatology per lake (ERA5 lake cell for the GSL, KPVU measurements for Utah Lake, ERA5 mountain cell for the tarns) and fetch-limited slope variance from the Elfouhaily spectrum; the constant 4 m/s placeholder is gone from `apps/stw`. Overpass `lakes.colour_err` on the render: Utah Lake passes (1.09 / 1.05 / 1.17); the GSL still fails in red and blue (2.03 / 1.15 / 1.35), and the L2 reference's negative NIR shows the test cannot separate glint from atmospheric-correction bias. Explicit waves (FFT cascades, wave_stats_err) are step B.
- 2026-12-12: water-lakes-0005 step B.1 (claude-agent-waves). CPU reference wave field (`src/waves.rs`): Elfouhaily-shaped spectrum fitted to the Hasselmann 1973 fetch laws, Hasselmann 1980 spreading, TMA, per-component slope budget against Cox-Munk x fetch factor, three hashed 256^2 cascades with 2,048 s quantized dispersion. `lakes.wave_stats_err` 2.8% and `water.mss_vs_coxmunk` 1.5% (both pass). Found: Kahma-Calkoen (Elfouhaily's own) energy law gives 1.33x the Hs of Hasselmann 1973 at short fetch, and Hasselmann spreading makes the short-wave tail more isotropic than Cox-Munk, so the budget has to be per component.
- 2026-12-12: water-lakes-0005 step B.2 (claude-agent-waves). GPU cascades `water.waves` (0.015 ms p99 on the L40S, budget 0.1; CPU vs GPU 4e-4 relative), explicit wave normals in `water.surface` with the footprint fade and per-component slope budget, sky reflection as a facet quadrature (fixes zero sky reflection at nadir from a truncated Bruneton fit). `pass.water` 0.186 ms at a full-screen lake (was 0.085). orbit_shots_check 6/6. `lakes.lod_radiance_delta` still unmeasured (no lod-pair scene); on/off proxy at eye height: whole frame within 2.7%, distance bands up to 11.5%.
- 2026-12-12: water-lakes-0005 step B.3 (claude-agent-waves). Field rebuild moved to a worker thread (worst frame through 20 forced rebuilds 4.05 ms vs 6.86 ms max without, was a 50 to 100 ms hitch). `lod-pair-gsl` built: `lakes.lod_radiance_delta` mean 0.03%, p95 0.01% (pass; same-camera on/off at 1 km, partly faded cascades); eye-height bands GSL -7.5 to +5.8%. Filed water-lakes-0011 (Utah Lake bed above level).
- 2026-12-12: water-lakes-0005 step C (claude-agent-waves). Eye-height set added to `lod-pair-gsl`; visible-area averaging fixed in both paths (closed-form mean, Gauss rule for the weight, masking fade, geometric-mean footprint, bilinear-aware residual, gusts on the total); scoring moved to a float per-term GPU dump (the stills-based numbers were void: clipping and the wrong response curve): eye mean 1.3%, p95 6.2%, far 0.0%, pass. Per-pixel effective fetch live (5 rays within 45 deg plus 540 m smoothing; the single-ray map drew calm lanes). Table moved from a static const array (21.7 ms) to a buffer: `water` p99 0.184 ms.
- 2026-12-12: water-lakes-0005 step D (claude-agent-waves). Explicit and residual slopes composed exactly for the sky reflection and upwelling (floor plus ramp split of the visible-area weight, ramp rule over z*): eye mean 1.3% to 0.6%, p95 6.2% to 3.9%; near-field sky deficit (-5 to -13%) gone, glint is now the near-field term to fix. `water` p99 0.184 to 0.250 ms (L40S).
- 2026-12-12: water-lakes-0005 world clock (claude-agent-waves). Wave and gust time is the world clock's instant (ADR 0039: seconds since 1970 UTC, reduced mod 2,048 s in `pass.rs`), so waves are a pure function of the world instant. `apps/stw` defaults to `--clock-rate 1` in a window (the owner sees moving water) and 0 headless; the clock advances by the frame's simulated time (the path's fixed step in playback), and `lod-pair-gsl` sets `--clock-rate 1`. lod-pair with the rate set (quick, L40S, step D included): eye mean 0.9%, p95 2.9%, worst cell +16% (sun 30 / 10 m/s toward the sun, glint); far 0.0%; pass. A rerun of one case is not bit-identical (mean radiance differs by 0.08% with waves, 0.0006% without), so nondeterminism remains from sources other than the clock, such as the asynchronous field and fetch builds.
- 2026-12-12: water-lakes-0005 step E (claude-agent-waves). Glint over explicit plus residual slopes (`glint_shifted`): the statistical BRDF in the local frame with the residual slope pdf centred on the explicit slope, Smith masking for the total slopes, no pixel weight. Over the explicit slopes this averages exactly to the statistical glint, because the two Gaussians convolve to the total. Step C's tilted-frame BRDF with the visible-area weight was +24 to +65% too bright at 1 to 10 deg view toward the sun (CPU model; live it was +48 to +52%). Live, eye lod-pair with `--clock-rate 1` (quick, L40S): mean 0.9% to 0.5%, p95 2.9% (unchanged), worst cell +16.3% to -4.3%; 5 to 40 m diagnostic -2.4 to +1.6% (was -0.7 to +4.9%). To-sun glint at 5 to 80 m is now -9 to +5% at 10 m/s and -20 to +24% at 5 m/s, where the sparkle is sparse and the 330-frame average is noisy (was +48 to +52%). In the 90-deg-right cases on-arm glint reads 0 against a tiny off-arm value (the residual pdf's tail underflows); that is negligible in radiance. Far 0.0%. `water` p99 0.2435 ms at the Gilbert Bay eye view (0.250 with step D: the tilted frame is gone; exclusive, 56 of 56 clock samples P0). clippy -D warnings clean.

### 2026-12-12, water-lakes-0013, accelerated world time

The Olympus orbit advances 16 h 15 min in 24 seconds. Each of 162 six-minute crossings used to integrate the spectrum twice per body, on top of doing so every frame for the closest body. Fetch-map geometry and wave selection need only the east and north components rounded to the GPU table's f32 precision. The table still evaluates the exact slope factor from f64 wind. Wave field construction does that work on the existing worker. At the crossings CPU part 3 (which includes lakes) fell from 6.350 to 3.070 ms median on L40S, and from 0.571 to 0.018 ms between crossings. Whole-flight 1080p100 frame p99 fell from 11.759 to 9.386 ms, GPU p99 rose from 8.313 to 8.332 ms. These are diagnostics with median busy clock 94% of maximum. The reference desktop was not tested.

The Twin Peaks cirque tarn has zero fetch in the measured grid. At 2.7 m/s and the existing fetch floors, fitting the 10 m wave shape to the 1 m variance target returned du = -1 and dc = -1.416. Negative energy led to NaN amplitudes. Even removing all high-frequency energy left long waves at 0.0147 resolved variance for 0.0091 total. When the fit is infeasible, bound both angular weights and reduce energy just enough for both slope components to fit. This preserves peak frequency at the cost of significant wave height. The measured 1 to 50 km cases retain their original solution.

### Lake Blanche focused climb, 2026-12-12

The local study uses `bench/paths/blanche-shore.path.toml`. Build a separate
June region with `water-build --month 6 --tarn-source "$STW_DATA/derived/water-lakes/v1" --body 3 --out "$STW_DATA/derived/water-lakes/blanche-v1"`.
Set STW_WATER_LAKES to that output root. The centroid must be inside the
flattened water. This study region replaces the regional map for the run.
It does not yet page alongside the regional product.

| June body 3 | Regional | Local |
|---|---:|---:|
| North to south cell spacing (m) | 92.66 | 2 |
| Wet half-resolution wind samples | 1 | 1867 |
| GPU shore distance increment (m) | 50 | 0.25 |
| Wind fetch at E 1.4 N 0.6 (m) | 140 | 76 |

The 7481 wet cells represent a connected surface. Depth still uses the
assumed 0.15 bed slope. STW_LAKES_SCENE=1 enables the HDR scene reflection
trial. A recent higher view supplies distant radiance when tilting down.
It cannot recover unseen scenery, and previously visible objects can persist.
In 720p50 frames at 10 through 14 seconds, rows 295..459, outer 74 pixels
each side, fraction with B above G+6 and R+30 fell from 71.9/71.5 percent
to 6.6/0 percent in run 12. This measures a specific blue edge artifact.

### Lake surface and contact, 2026-12-12

Sample phase at the intersection of the view ray and free surface.
A fourth FFT packs two real wave heights into one complex transform.
The moving coverage test uses the height at the receiving rock. Within
the scene reflection path the shallows retain bottom contrast, with a
differential Snell offset from the dry image. Screen-space refraction
cannot show hidden substrate. There is no breaking-wave or runup solver.

At 3.9 m/s and 76 m fetch the CPU wave test produced RMS heights 4.32
and 0.44 mm. The maximum relative RMS error printed for the GPU heights
was 0.00042 across the three test cases. On blanche-rim frames 50..170
at 1080p50, mean adjacent luma change in x 1320..1439, y 478..567 was
0.07, 0.95 and 2.72 for 0, 3.9 and 6.7 m/s. Dry control x 805..924,
y 565..654 was 0.14, 0.11 and 0.09. Trial 120 sent the fastest modes
to the statistical term. It raised the strong-wind p99 difference from
28 to 43, so it was dropped. See docs/research/lake-blanche-seasonal-surface.md.

### Freshwater ice comparison, 2026-12-12

Proposed optical experiment in the live lake pass, independent of the
seasonal snow-on-land field. `STW_LAKES_ICE=progress,ice_m,snow_m` sets
a prescribed state on freshwater lakes and ponds. Omit it or set
`0,0,0` for open water. Progress is an extent control in [0,1]. Actual
coverage also depends on the distance to shore and wind. The ice and
snow thicknesses in metres are independent comparison inputs. They do
not specify a safe load or local freeze date. See
[the field evidence and limitations](../../docs/research/lake-ice.md).

| Trial | STW_LAKES_ICE | STW_LAKES_WIND (east, north m/s) |
|---|---|---|
| First rim | `.2,.025,0` | `2.5,.6` |
| Partial, mobile plates | `.53,.11,.002` | `4.6,.7` |
| Consolidated, bare | `1,.23,0` | `2.5,.6` |
| Patchy drifts | `1,.32,.035` | `4.6,.7` |
| Snow blanket | `1,.42,.13` | `1.2,.5` |

Use `apps/stw` with the Blanche derived inputs and view settings, replacing
the launcher wind and date. For trial 08 compare `--snow --utc
2013-02-01T17:40 --path blanche-rim` at frame 100, 1280x720, 48 warm
frames. Gray pixels above 230 in x 948..1227, y 126..442 fell from
27.42% open to 4.68% at progress .37, ice .05 m and snow .002 m.
Slab transmission uses the mean bottom under the ice. The exposed wall
is an analytic edge treatment. Physical collision, mechanical cracking,
melt pools and a heat budget are still open. Ice is disabled during the
liquid diagnostic views and per-term dumps.

Trial 09 on `blanche-shore`, live headless, input script `25 quit`,
1080p at 60 Hz, exclusive L40S, median P0 clock 2520/2520 MHz.
The partial and open runs use identical 4.6,0.7 m/s wind.

| Metric | Open | Partial |
|---|---:|---:|
| Average fps | 59.64 | 59.73 |
| Wall p99 ms | 16.889 | 16.887 |
| Intervals above 1000/30 ms | 6/1311 | 6/1313 |
| Peak wall ms | 33.558 | 33.356 |
| Water median ms | 0.293 | 0.343 |
| Water p99 ms | 0.380 | 0.460 |

Water p99 exceeded the proposed 0.4 ms slice in the partial run. Recheck
on the reference GPU and profile the low-angle part of the path at 12 s.
Always unset STW_WATER_LAKES before region tests. They expect the region
containing Great Salt Lake, which the Blanche-only raster omits.

## 0017. Surface water and river exchange, experimental

Maturity unchanged. [ADR 0049](../../docs/decisions/0049-surface-runoff.md)
and [research](../../docs/research/local-runoff.md). The app owns the
bounded event. The lake consumes impacts and receiving flux. This does
not update seasonal water levels or the regional river discharge.

Run from the repository root against June data on the pod. Build
stw-app before taking a shared lock. The storm path uses the local
Blanche raster. For the second path use the regional v2 raster, remove
STW_RUNOFF, use tools/river-bend.path.toml from this layer and enable
--rivers. STW_INLETS=1 enables the optional crossing search at startup.

```sh
export STW_WATER_LAKES="$STW_DATA/derived/water-lakes/blanche-v1"
export STW_LAKES_SCENE=1 STW_LAKES_WIND=.48,.18 STW_WARM_START=1
export STW_RUNOFF=40.606146,-111.692602,64,18,8,7,1340643601
tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" \
  --headless --no-hud --no-forest --size 1280x720 --utc 2012-06-25T17:00 \
  --materials analytic --micro --rock --near-shadows --sky-vis --taa on \
  --path layers/water-lakes/tools/storm.path.toml --clock-rate 1 --once \
  --step 2 --record-fps 50 --record /tmp/stw-storm.mp4
unset STW_RUNOFF STW_WATER_LAKES STW_LAKES_SCENE STW_LAKES_WIND STW_WARM_START
```

STW_RUNOFF fields are latitude and longitude in degrees, rain in mm/h,
spring in L/s, infiltration capacity in mm/h, duration in seconds
and start in Unix seconds. At 20 Hz the 97 by 97 grid routes mobile
water over 25 cm terrain samples using integer columns. A dry rewind
resets and replays. A large time jump has a catch-up cost. The
prescribed pulse lasts at most 120 s, followed by 120 s of recession.
Residual water is counted but the visualization fades in the last five
seconds. The local budget distinguishes infiltration, stored volume,
open edges, lakes and channels. Only the first receiving lake gets
the local ripple. Loose rock instances do not displace grid water.
STW_RIVER_BLOCKS=lat,lon adds one patch of channel stones with --rivers.
Use STW_STONE_MATERIAL=3 for the wet mineral response.

### 2026-12-12 log

| Check | Result |
| --- | --- |
| Integer volume error, unit ramps and depression | 0 column units |
| Seven-second storm, 10 s after onset | 175.933 L added, 104.765 L to lake, 8.816 L absorbed, 0.137 L edge, about 62.215 L stored |
| Creek rain, 130, wall p99 / GPU p99 / water p99 | 26.010 / 11.233 / 0.254 ms |
| Blanche rain, 131, nine impact candidates | 15.006 / 8.368 / 0.511 ms |
| Blanche rain, 132, four impact candidates | 16.000 / 9.125 / 0.493 ms |

L40S, exclusive, 1920x1080 offscreen with clouds, forest and
understory, 12 s, 1 ms presentation quantum. Median P0 clock 2520 MHz.
The water group includes channels, with FFT waves timed separately.
The 132 run had no wall interval above 33.33 ms, 130 had four of
798. Both still miss a budget, total GPU on the creek and water on
the lake. The 4070 SUPER gate is unverified. A dynamic inlet loop
stalled three test captures. Fixed unrolling restored rendering.
Channel and wave motion now follow world time, including when paused.
Full rendered creek repeats differed by 1.44/255 mean absolute RGB
in JPEG captures. Only the grid state passed exact replay.

### 2026-12-13. Reflected clouds and filtered waves, 0018

[ADR 0055](../../docs/decisions/0055-water-sky.md) proposes directional
cloud lighting and visible sky reflection. When using STW_LAKES_SCENE=1
register_environment saves the lit view after clouds for offscreen rays.
The sky-tilt and ripple-descent paths test the transition. Two filtered
versions of the long cascade keep the same wave phases through distance
changes. [Controls and visual review](../../docs/research/water-sky-0018.md).

| L40S 1080p, windy tilt, warm | Result |
|---|---:|
| Lake surface p99 | 0.412 ms |
| Wave transforms p99 | 0.021 ms |
| Environment capture p99 | 0.014 ms |
| Full scene GPU p99 | 10.426 ms |
| Largest row step at held tilt, before and after | 4.761 to 0.346 / 255 |

Four startup intervals exceeded 33.33 ms. The reference GPU gate is open.

2026-12-13, 0019. The STW_BANK_BLOCKS shoreline study probes nearby
level-23 terrain at a seeded offset. Shallow roots must have adjacent
raised land and sink in proportion to estimated support. The matched
ripple-descent went from 22,668 to 23,051 clasts, with all 37 app tests
passing. Estimated support is not surveyed bathymetry. This study is
still scoped to the local Blanche bank. The post-change capture was a
visual run only. Some shore stretches are still straight.

### 2026-12-13, neighbouring tarns (0020)

The terrain retained the colour of the two neighbouring lakes when the old local product only drew water for body 3. See [295](../../gallery/2026-12-13/storm-295.jpg) and [306](../../gallery/2026-12-13/storm-306.jpg). Build a separate grouped raster for the live Blanche script with the existing June regional source.

```sh
root="${STW_DATA:-/data/stw}/derived/water-lakes"
water-build --month 6 --tarn-source "$root/v1" --body 3,4,5 --out "$root/blanche-three-v1"
```

The 512 by 512 window moves by whole fetch cells from the first centroid. Each lake fills independently from its own measured level. Nearest water assigns the 12 m fringe. A shore touching the window edge rejects the build. The single-body invocation reproduced the four original raster files byte for byte. The grouped raster had 7,481, 2,665 and 2,636 wet cells with the correct body at each centroid. Only the nearest gets explicit waves. Bathymetry remains synthetic.

L40S 1080p runs 309 and 310 began at 880 m. Water GPU p99 increased from 0.103 to 0.128 ms. Total GPU p99 was 15.094 and 15.081 ms. Mean FPS was 47.90 and 47.62. Clocks were at maximum for 100 and 97 of the last 100 samples. These diagnostic runs do not clear the desktop Dive gate.

### 2026-12-24, shoreline and mirror (swarm water-snow, ADR 0099)

- Lakes now mirror the scene by default. Beyond the frame they mirror a panorama of the generated terrain (`src/mirror.rs`, about 0.4 s on a worker thread at 1536 x 256; the current 2048 x 384 was not timed).
- The regional raster's shore distance is useless within 90 m of a bank. The worker also builds a 1.25 m shore map, which gives a flat shelf, visible stones, silt, weed and a wet band 11 to 18 cm above the water.
- Three smear taps spaced by the full residual slope drew three copies of the skyline. Keep taps under half a sigma and draw the rest as ripple strokes.
- naga rejects a Slang function that returns from inside an unrolled loop once it is inlined several times ("can't be introduced, it's already in scope"). Use flags.
- The zero-fetch NaN was already fixed by `set_budget`. `slope_variance_is_finite_from_zero_fetch_up` now sweeps wind, fetch and depth.
- Known gaps: no trees in the off-screen mirror, terrain reflects without snow in winter, one mirror for all lakes in view, bottom stones have no shaded sides.

### 2026-12-25, tests that hold the mirror and the optics (swarm hold-lake)

`src/contract.rs` holds ADR 0099, ADR 0055 and this README to their word, on a synthetic ground
whose answers are known in ECEF (no data, no GPU). Shader code appears there as twins, so a
change to `mirror_land`, the sky quadrature or the glint needs the same change there. What the
tests found, and what is now fixed:

| Promise | Before | Now |
|---|---|---|
| The mirror shows the drawn terrain at its place (to 45 km) | up to 5.15 mrad sideways, 0.46 mrad up (sphere, refraction the renderer does not draw) | 0.02 and 0.00 mrad |
| The mirror hands over to sky with a fade | mountains cut off at 45 km with 47% of their contrast | fades from 35 to 45 km, largest step 0.1% |
| The mirror starts from the water ahead | on the Great Salt Lake from its mean level, median 0.37 m and at most 1.8 m under the water drawn there | the body's level at that point |
| Parallax correction finds the mountain from every water point | 32 of 180 rays onto mountains returned sky, water 1.4 to 2.5 km from the anchor, mountains at 6 to 20 km | 4 of 180 |

Held as they are: Fresnel at 0 to 90 degrees against the textbook equations, reflected plus
upwelling light at most what arrives, finite light at grazing view and sun, Cox and Munk's slope
law times fetch and threshold, tarn shelter, one slope budget for drawn and unresolved waves, the
shore map, the stored surface free of light, and the real skyline round Lake Blanche (p90 0.5 rows).

Without a CPU test: the order screen, last higher view, panorama, sky and their fades on screen
(ADR 0099, 3), the ripple strokes (5), the one-frame swap at a new anchor (named there as a
limit), trees missing above the frame, and the switches read when the GPU pass is made.

Every test was seen to fail once: five on the code before the fixes, the rest on copies with one
wrong value each. Rendered only after the change (Lake Blanche, three poses, nothing broken in
sight); a before and after pair is still missing.

### 2026-12-24, land in rough water (swarm water-snow)

Far water used three fixed facet rays and lifted any ray below the horizon to 0.57 degrees, so a third
of the light always hit whatever stood on the horizon: a low island became a tall box.
`land_share` replaces them: the share of facets that see land below the skyline, weighted by visible
area, Fresnel and slope, within 0.01 of the integral (test `land_share_matches_the_facet_integral`).
The skyline comes from the off-screen mirror by bisection. The mirrored land's snow share now comes
from the snow field around the camera instead of a fit to the screen.
