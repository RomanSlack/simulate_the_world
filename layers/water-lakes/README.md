# Layer: Lakes, ponds and marsh (`water-lakes`)

**Maturity:** M1 (Specced)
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
- **Brine shrimp (*Artemia franciscana*) and brine flies (*Ephydra*) thrive** at this salinity (Wurtsbaugh 2017 sets 130 g/L as the restoration target and notes reproduction fails above about 200 g/L). Shrimp grazing drives a seasonal algae cycle (winter-spring bloom, clearer summer water; Belovsky et al. 2011, Ecosphere 2(3); the exact June clarity is UNVERIFIED and is pinned by the colour reference task).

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

Guarantees: (1) the water surface of a body is exactly level in its vertical datum (equipotential); (2) coverage pages aggregate exactly (area-weighted) from children; (3) the shoreline the renderer shows at B3-B4 is the zero of `shore_signed_distance_m` within one terrain cell; (4) body ids and the body table are deterministic per world build; (5) the wave field is ephemeral and a pure function of (position, `SimTime`, wind, body, seed), as in `ocean`.

## Budgets

- **GPU time:** inside the shared `pass.water` <= 0.4 ms (ocean spec, proposed as a sub-line of Material resolve). Lake share on the golden paths: about 0.05 ms on `dive-orbit-to-grass` (lakes are a few hundred pixels from orbit and a small part of the frame at landing), up to the whole 0.4 ms on `valley-flyover` frames where the lake fills the screen (land material cost is then near zero, which is the argument for the shared line). Explicit-wave cascades for lakes are counted in `water.waves`, about 0.05 to 0.1 ms, only when explicit-wave water is within about 17 km.
- **VRAM:** budget 32 MB: Great Salt Lake fetch pages (5,500 km^2 at 200 m is 138,000 samples x 32 B = 4.4 MB), resident body and coverage pages around the camera (about 8 MB), IOP and spectrum tables (under 1 MB), margin.
- **Disk:** budget 0.5 GB: water body, coverage, fetch and lakebed-class pages for the Salt Lake showcase region and global natural lakes at coarse levels.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `lakes.gsl_area_err` (data accuracy): Great Salt Lake area at the chosen level from water coverage pages vs the USGS elevation-area-volume table at the same level after datum conversion | CPU, pipeline build of the Salt Lake region | <= 1% | not measured |
| `lakes.shoreline_err_m` (data accuracy): distance between the renderer's shoreline (CPU `shore_signed_distance_m` zero, cross-checked against the material-id buffer in nadir views) and the topobathymetric model's contour at the level, on 1,000 fixed transects | `bench/scenes/lakes/gsl-shore-transects`, `valley-flyover` frames at 1 to 3 km | median <= 2 m, p95 <= 10 m (provisional; the margins are nearly flat) | not measured |
| `lakes.coverage_consistency` (consistency contract): water fraction per coarse cell vs area-weighted mean of its children; rendered lake area from 400 km vs 3 km views downsampled to the same footprint | all coverage pages of a build; `bench/scenes/lakes/lod-pair-gsl` | <= 1 u8 step per page; <= 2% area | not measured |
| `lakes.colour_err` (data accuracy, colour): rendered nadir Rrs of the open Great Salt Lake at 440, 550, 680 nm vs Landsat 8/9 OLI Collection 2 surface reflectance (bands 2, 3, 4) over the south arm on dates when its measured salinity was within the natural 13 to 17% range, same month and sun | `bench/scenes/lakes/gsl-colour` (CPU model plus nadir render) | <= 25% per band (provisional) | not measured |
| `lakes.wave_stats_err` (physics): Hs and Tp of the generated wave field vs the fetch-limited relations for (5 m/s, 1 km), (10 m/s, 10 km), (10 m/s, 50 km) in deep water | CPU, FFT field statistics over 600 s of `SimTime` | <= 10% | not measured |
| `water.mss_vs_coxmunk` (physics, shared with `ocean`) | lake spectra at 2 to 15 m/s | total within 5%, residual >= 0 | not measured |
| `lakes.lod_radiance_delta` (consistency contract): mean radiance per 200 m block, explicit waves from 1 km vs statistical BRDF from 30 km, downsampled | `bench/scenes/lakes/lod-pair-gsl`, W = 5 and 10 m/s, sun at 30 and 60 deg | <= 3% mean, <= 8% p95 | not measured |
| `lakes.reflection_flip` (lighting): calm-water reflection of the surrounding cirque and sky | `bench/scenes/lakes/tarn-calm` vs Mitsuba 3 at 1,024 spp with identical geometry | FLIP <= 0.10 (provisional) | not measured |
| `pass.water` GPU ms p99 (shared) | `dive-orbit-to-grass`, `valley-flyover` | <= 0.4 ms | not measured |

Realism (from M3, after the human validation study): photo-matched views of the Great Salt Lake from the Wasatch benches and of Lake Blanche from its shore (evaluation only, `bench/references/`), compared on water-class patches with the engine's material-id buffer.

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

## Log

- 2026-12-10: spec written (claude-agent-water). Decisions: Great Salt Lake at 4,207.0 ft NGVD29 (1,282.3 m; Wurtsbaugh et al. 2017 natural mean) with the measured 1991 to 2020 seasonal cycle (+0.88 ft May, -0.86 ft November; 4,207.8 ft on 21 June), one undivided lake at about 15% salinity, no pink north arm; the measured 1991 to 2020 mean (4,197.2 ft, computed here from USGS daily values) rejected as human-depleted. Water surface is a level in the bed's own vertical datum; shoreline from the terrain intersection at fine bands and from coverage pages at coarse bands. Wind drives roughness, fetch-limited waves, gust patches and slicks through the shared slope budget. Shares the `water.surface` pass and `pass.water` 0.4 ms with `ocean`. ADR 0004 amendment proposed. Tasks water-lakes-0002 to 0008. M0 to M1.
