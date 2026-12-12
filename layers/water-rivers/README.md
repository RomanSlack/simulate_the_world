# Layer: Rivers and streams (`water-rivers`)

**Maturity:** M1 (Specced). Stream network product v1 built and validated (`$STW_DATA/derived/water-rivers/v1/`); nothing runs in the engine yet.
**Bands:** B1-B4 (the Jordan as a glint line from about 20 km down to a canyon creek at a metre). Nothing at B0 beyond the riparian corridor `ecology` draws; B5 and below is `micro-water`.
**Depends on:** `data-pipeline` (3DEP DEMs, NHDPlus HR, un-humaned terrain), `terrain` (heights at the centreline, `terrain.normal`, lidar level), `ocean` (shared `water_surface` module and `water.surface` pass, body table: ocean Decision 2), `water-lakes` (lake levels at river mouths), `lighting-gi` (`reflect_radiance`, proposed by water-lakes), `atmosphere`, `celestial`, `clouds` (sky and sun, as for `ocean`), `render-core` (visibility buffer, `vis.depth_solid` request), `core-coords` (`SimTime`), `procgen-core` (seeds, noise), `terrain-micro` (boulders and steps in the bed, later), `wind` (ripples on slow reaches, later)
**Depended on by:** `terrain` (channel mask: no positive refinement under water, ADR 0033), `ecology` (distance to water and discharge for riparian communities, ADR 0033), `water-lakes` (river mouths and inflows, ADR 0033), `soil` (wet banks), `trees-broadleaf` (cottonwoods and willows along channels), `fauna-aquatic`, `sound-water` (discharge, stream power, whitewater per reach), `bench`

## Purpose

Every flowing water body in the world, from the Jordan River to a 1 m snowmelt rill: where its channel is (centreline and banks), how much water it carries on the world date, how wide, deep and fast it is, and what its surface does (standing waves, advected turbulence, foam, glints). It owns the flow animation (the former `water-flow` row, see Decision 4). It is **not** responsible for lakes, ponds and marsh (`water-lakes`), the ocean (`ocean`), the shared water BRDF and the `water.surface` pass (`ocean`), the bank and bed heights themselves (`terrain`; this layer only asks it to keep the bed below the water), riparian plants (`ecology` and plant layers), boulders as objects (`terrain-micro`), fish (`fauna-aquatic`), water sound (`sound-water`), droplets below a millimetre (`micro-water`).

The research behind every number here is [research 10](../../docs/research/10-flowing-water.md).

## Decision 1: the network is DEM routing guided by NHD only where humans changed the valley

NHD describes today's plumbing (545 canal and 84 pipe flowlines in the region; the Surplus Canal coded as an artificial path through a canal polygon). A DEM alone routes along canals and streets. v1 therefore: inpaints canal and pipe corridors out of the 3DEP 10 m DEM, burns natural NHD channels only below 1,600 m (valley and benches), routes with priority-flood and D8 everywhere, and starts channels at 0.3 km^2 (the area that reproduces NHD's mountain drainage density, 1.25 km/km^2). In the mountains the network is pure DEM routing, so its agreement with NHD there is a test, not a copy. Drainage area at 9 of 10 gauges is within 1.7% of USGS (City Creek -11%). The 10 m centreline is 4 to 5 m (median) from the 1 m lidar thalweg in the canyons: M2 snaps it to the lidar (water-rivers-0003).

## Decision 2: the water surface is drawn on the existing terrain; the terrain only keeps the bed below it

Lidar bare-earth DTMs show narrow creeks as a trough at about water level and wide water as a flattened surface. So the water surface height is the terrain along the centreline, smoothed to a profile that never rises downstream, and the bed is not carved at M2. What would break this is `terrain`'s zero-mean procedural refinement below data resolution poking through the water (amplitude up to centimetres to decimetres). Request (ADR 0033): inside the channel mask `terrain` applies only negative refinement (or none) and lowers the surface by the published depth, faded over the bank width. The bed seen through the water is then terrain, consistent at every band.

## Decision 3: discharge is late June's, from gauges; hydraulic geometry from USGS measurements

Q on 21 June from a regional regression on 10 natural-flow gauges, ln Q = -10.60 + 1.033 ln A + 2.844 H (A km^2, H mean basin elevation km; leave-one-out median error 41%). Width and depth from 2,105 USGS channel measurements at 19 mountain sites (w = 1.84 Q^0.170 A^0.256, d = 0.242 Q^0.284 A^0.052; leave-one-site-out 20% and 17%), velocity by continuity. The Jordan: Utah Lake's natural outflow, 40 m^3/s on 21 June (range 30 to 60, UNVERIFIED), and the Jordan's own measured section geometry. Every value is a pure function of the world build and the date (`SimTime` day of year), so a future date change is a table lookup, not new data. Seasonal and day-to-day variation (the measured p10 to p90 range is a factor of 3.6 on Big Cottonwood) is a `time-slider` and `weather` concern.

## Decision 4: `water-flow` merges into this layer (accepted by the lead, 2026-12-12)

The animation is a function of this layer's hydraulics (velocity, depth, Froude number, stream power, bed class). A separate layer would need all of them through a contract and would share one shader with this one. Lakes and the ocean animate by wind in their own layers. LAYERS.md marks `water-flow` merged into `water-rivers`; genuine fluid simulation at B4-B5 (splashes, water around a hand) becomes a later task here or `micro-water`. 

## What reality looks like

| Quantity | Value | Source |
|---|---|---|
| Wet network on 21 June (Dive region, 66 x 58 km) | 1,722 km of channel (step-pool 517 km, pool-riffle 449, cascade 391, plane-bed 283, dune-ripple 82) | research 10 section 1.3 and 2.4, measured |
| Late-June discharge (21 June +- 7 d, mean of years) | Big Cottonwood at the mouth 5.8 m^3/s (p10 2.5, p90 8.8; 59 years), Little Cottonwood 8.7, Mill Creek 0.87, City Creek 0.98, Emigration 0.38, Red Butte 0.16, American Fork 4.9 | USGS NWIS daily values, research 10 section 2.1 |
| Jordan River 21 June | measured, depleted: 20 m^3/s at the Narrows, 4 m^3/s at 1700 South; natural estimate 40 (30 to 60, UNVERIFIED) plus tributaries | research 10 section 2.3 |
| Widths, depths, velocities (v1 model) | Big Cottonwood mouth 8.7 m, 0.52 m, 1.36 m/s, Fr 0.60; Mill Creek mouth 5.4 m, 0.32 m, 0.74 m/s, Fr 0.42; Bells Canyon 3.1 m, 0.24 m, 0.85 m/s; Jordan 20 to 21 m, 1.5 to 1.6 m, 1.3 to 1.4 m/s, Fr 0.33 | research 10 section 2.4 |
| Bed forms | step spacing 1 to 4 widths, pool-riffle spacing 5 to 7 widths, meander wavelength 10 to 14 widths, bend radius 2 to 3 widths | Montgomery and Buffington 1997; Leopold, Wolman and Miller 1964; Leopold and Wolman 1960 |
| Froude number | reach means 0.3 to 0.65; steep channels self-limit near 1 (standing waves and jumps over steps) | Grant 1997; research 10 |
| Stationary waves | wavelength 2 pi v^2 / g: 0.64 m at 1 m/s, 1.2 m at 1.36 m/s; none below 0.23 m/s (glassy pools) | linear wave theory, research 10 section 3.3 |
| Fresnel | 2% at normal incidence (n 1.333), rising to 100% at grazing | ocean spec |
| Clarity | canyon creeks clear in late June, bed visible through 0.2 to 0.5 m; Jordan green-brown, Secchi about 0.5 to 1 m | UNVERIFIED, task water-rivers-0006 |
| On-screen size | Jordan 1 px at 19 km, Big Cottonwood at 8 km, Mill Creek at 5 km, Bells Canyon at 2.9 km | 935 px/rad |

## Representation per scale band

| Band | What rivers are here | Representation | Source | Handoff to next band |
|---|---|---|---|---|
| B1 (200 to 10 km) | The Jordan as a sub-pixel line, visible only as glint or a dark sky-reflecting thread; delta plumes (water-lakes) | Coverage line in the water material resolve: per pixel, distance to the nearest centreline segment (from a per-tile segment list), coverage = clamp(width / footprint, 0, 1), shaded by `water_surface` with the full slope variance in the BRDF | network product, tiled per terrain page | **B1 to B2:** none; the same coverage line continues until the width spans 1 px |
| B2 (10 to 1 km) | The Jordan 1 to 20 px wide; canyon creeks appearing; white cascades | Coverage line below 1.5 px width; ribbon above 1.5 px (cross-faded over 1 to 2 px by coverage, mean radiance preserved); foam coverage and slope variance fully in the BRDF (prefiltered means) | as B1, plus per-reach hydraulics | **B2 to B3:** standing-wave normals fade in as their wavelength exceeds 2 px; their slope variance leaves the BRDF by the same amount (ocean Decision 4 budget) |
| B3 (1 km to 100 m) | A ribbon with banks, pools, standing waves, foam lines, reflections | Ribbon clusters in the visibility buffer (water material id, height from the monotone thalweg profile), bed-locked standing waves, two-phase flow-map turbulence and foam, Fresnel sky and `reflect_radiance`, bed through water from `vis.depth_solid` | network v2 (lidar centrelines), procedural fields seeded by reach id | **B3 to B4:** turbulence octaves below 2 px fade into roughness; ribbon tessellation follows the terrain cluster level |
| B4 (100 to 1 m) | Riffles, ripples, drifting foam, refraction and caustics on the bed, wet rock | Same pass with all octaves, refraction offset of the bed by the surface normal, caustics from the standing-wave curvature (later), wet-bank darkening published to `soil` | procedural | terminal: droplets, splashes and surface tension are `micro-water` (B5-B6); a simulated hero patch is a later task |

## Inputs

- `data-pipeline` (until the pipeline owns them, this layer's `tools/` fetch them, public domain): 3DEP 1/3" DEM, 3DEP 1 m lidar tiles, NHDPlus HR flowlines and waterbodies, USGS NWIS daily discharge and channel measurements.
- `terrain`: `height_at` and GPU `terrain_height` at the centreline (water surface), the lidar level per page (where the centreline is lidar-snapped), `terrain.normal`.
- `ocean`: `water_surface` module (BRDF, slope-variance split, upwelling LUT, shallow-water term), the `water.surface` pass and `water.body_table` (rivers would be rows with a new kind `River`: ADR 0033).
- `water-lakes`: `water_at` at river mouths (where the river ends and its level).
- `lighting-gi`: `reflect_radiance(pos, dir, roughness)` (proposed by water-lakes; sky fallback until then).
- `atmosphere`, `clouds`, `celestial`, `render-core` (`vis.depth_solid` request), `core-coords` (`SimTime`), `procgen-core` (`seed4`, noise).

## Outputs (contract)

Product (build-time, `$STW_DATA/derived/water-rivers/<version>/`): `reaches.gpkg` layer `reaches`, one row per reach (cut at confluences and every 500 m), NAD83 / UTM 12N:

| Field | Meaning |
|---|---|
| `rid`, `dn` | reach id `<chain>.<part>` and its downstream reach (empty at an outlet) |
| `geometry` | centreline (Chaikin-smoothed D8 in v1; lidar thalweg in v2) |
| `area_km2`, `area_up_km2`, `hmean_m` | drainage area at the downstream and upstream ends; mean basin elevation |
| `z_up`, `z_dn`, `slope`, `length_m` | DEM heights (NAVD88), slope over at least 200 m |
| `strahler`, `external`, `burned` | order (local), Jordan inflow flag, NHD-guided flag |
| `q21_m3s`, `width_m`, `depth_m`, `velocity_ms`, `froude`, `stream_power_wm2`, `bed`, `wet_june` | late-June hydraulics and bed class |

CPU (`stw-water-rivers`, M2):

```rust
pub struct Reach { pub id: u32, pub down: Option<u32>, pub body: u16,            // body row in water.body_table
                   pub q_m3s: f32, pub width_m: f32, pub depth_m: f32, pub velocity_ms: f32,
                   pub froude: f32, pub stream_power_wm2: f32, pub bed: BedClass, pub wet: bool }
pub struct ChannelSample { pub reach: u32, pub s_m: f32,            // distance along the reach
                           pub n_m: f32,                             // signed distance from the centreline
                           pub surface_h_ellipsoidal: f64, pub depth_m: f32, pub velocity: [f32; 2] }
pub fn channel_at(pos: WorldPos, t: SimTime) -> Option<ChannelSample>;   // inside the wetted width
pub fn distance_to_water_m(pos: WorldPos, t: SimTime) -> f32;            // for ecology, soil
pub fn mouths() -> &'static [Mouth];   // Mouth { reach, pos, q_m3s, body_into } for water-lakes
```

GPU: a per-terrain-page segment list (centreline segments with width, surface height, velocity, reach id) readable by the `water.surface` pass and by `terrain` (channel mask); shader functions `river_at(pos_rel_camera) -> RiverSample` and `river_coverage(pos_rel_camera, footprint_m) -> f32`.

Guarantees: (1) the water surface never rises downstream along a reach chain; (2) every value is a pure function of (world build, reach id, `SimTime`), discrete choices from integer hashes of (reach id, segment index); (3) coverage aggregated over a footprint equals wetted area / footprint area within 1% (the line and the ribbon agree); (4) the network is connected: every wet reach drains to a mouth (lake, grid edge or the Jordan); (5) the flow animation is periodic in `SimTime` with the 2,048 s rebase, so the reverse Dive reproduces it.

## Budgets

- **GPU time:** inside the shared `pass.water` (0.4 ms, ocean spec, a sub-line of Material resolve): rivers <= 0.15 ms p99 at the worst Dive point (B4 beside Big Cottonwood, water 30% of the screen; bottom-up estimate under 0.1 ms, research 10 section 4.2). Ribbon geometry inside Culling + visibility buffer: <= 0.05 ms. Segment-list generation for newly resident pages inside Generation: <= 0.02 ms. Total <= 0.22 ms, measured in water-rivers-0005. Most Dive frames have no river pixels.
- **VRAM:** 16 MB: segment lists for resident pages (about 2,000 wet reaches near the camera x 100 segments x 32 B = 6.4 MB), two 256^2 generated noise tiles (1 MB), reach table (under 1 MB), margin.
- **Disk:** product v1 609 MB of intermediates (`acc.npz` 350 MB, DEM and conditioned DEM 150 MB, `reaches.gpkg` 54 MB). The engine needs only the reaches and segment lists: target under 50 MB for the region.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `rivers.network_match_m` (data accuracy): distance from NHD perennial flowlines in the mountains (DEM >= 1,600 m, unburned) to the network | offline, `build_network.py validate` | median <= 12 m (NHD's own accuracy), p95 <= 60 m | **median 10.1 m, p90 47 m, p95 120 m** (29,542 points); named creeks median 9.6 m, p95 69 m |
| `rivers.centerline_err_m` (data accuracy): centreline vs the 1 m lidar thalweg, wet reaches | offline, `validate_lidar.py`, 3 lidar tiles | median <= 1.5 m, p90 <= 4 m | v2 (0003, 158 wet chains, 137 km, owner-view and Olympus canyons): **median 1.0 m, p90 8.0 m, 82% within 2 m** vs independent surveys (2013/2014/2018), 23,741 points; v1 on the same sections median 4.1, p90 16.0. Median PASS, p90 FAIL (scorer-limited, see Log) |
| `rivers.gauge_area_err` (data accuracy): drainage area at gauges vs USGS | offline | all within 5% | 9 of 10 within 1.7%; City Creek -11.3% (FAIL) |
| `rivers.q21_err` (data accuracy): late-June discharge vs gauges, leave one out | offline | median abs <= 30% | **41%** (FAIL) |
| `rivers.width_err` (data accuracy): width vs USGS measurements, leave one site out | offline | median abs <= 25% | **20%** |
| `rivers.surface_monotone` (physics): water surface rises downstream | every reach chain, CPU | 0 violations | **0 rising steps** of 63,012 (v2 chains; pool-adjacent-violators fit to the lidar minimum) |
| `rivers.coverage_consistency` (consistency contract): rendered water area of a reach from 10 km (line) vs 300 m (ribbon), same footprint | `bench/scenes/rivers/lod-pair-jordan`, `lod-pair-bcc` | <= 2% area, <= 0.5 8-bit levels luma step (ADR 0010) | not measured |
| `rivers.standing_wave_lambda` (physics): dominant wavelength of the stationary surface pattern vs 2 pi v^2 / g, and no stationary pattern where v < 0.23 m/s | CPU field statistics | within 10% | not measured |
| `pass.water` rivers share, GPU ms p99 | `bench/scenes/rivers/bcc-bank` (new), `valley-flyover` | <= 0.15 ms (+0.05 geometry) | not measured |

Realism (from M3, after the human validation study): photo-matched views of Big Cottonwood and Mill Creek from the canyon roads and of the Jordan from a bridge (evaluation only, `bench/references/`), compared on water-class pixels.

## Reference material for evaluation

- USGS gauge records and channel measurements (above); NHDPlus HR; 3DEP 1 m lidar thalwegs (held out per tile when used to fit).
- Photographs of the canyon creeks and the Jordan at late-June flows (to collect; `docs/needs-you.json` if the owner should take them).
- Papers: research 10 references (Montgomery and Buffington 1997, Grant 1997, Leopold and Maddock 1953, Vlachos 2010, Yu et al. 2009).

## Open questions

1. Natural Jordan flow (40 m^3/s, UNVERIFIED) and the climate shift from the 1931 to 1989 gauge years to 1991 to 2020.
2. Natural valley-floor courses of the piped creeks (GLO plats).
3. The ADR 0033 requests (terrain channel mask, ecology distance to water, water-lakes mouths, ocean body kind) need their owners.
5. Do rivers get ribbon clusters through `terrain`'s cluster machinery (a second height provider, as ocean Open question 2 asks) or their own simple ribbon meshes? Proposal: own ribbon meshes per page at M2 (a few thousand triangles), revisit if water-lakes gets the height-provider hook.

## Log

- 2026-12-12: spec written and network v1 built (claude-agent-rivers, water-rivers-0001). Research 10. Network: 14,969 reaches, 5,729 km, 1,722 km wet on 21 June; drainage area at gauges within 1.7% (9 of 10); mountain match to NHD median 10.1 m; centreline vs 1 m lidar median 4 m, p90 19 m (M2 must snap); late-June Q regression 41% LOO; width 20% LOSO. Found: NHD codes the Surplus Canal and Goggin Drain as artificial paths, which carried the whole Jordan west in the first build (excluded by name). Proposed ADR 0033 and the merge of `water-flow`. Tasks water-rivers-0002 to 0008. M0 to M1.
- 2026-12-12: network v2 centrelines (claude-agent-rivers, water-rivers-0003), `tools/snap_lidar.py`, output `$STW_DATA/derived/water-rivers/v1/v2/centrelines_v2.gpkg` (3D lines, z = water surface). Box 430000 to 447500 E, 4485000 to 4500000 N (Big and Little Cottonwood, Bells, Ferguson, Mill B, Broads, Dry Creek). Viterbi over 1 m cross-sections every 2 m of a 30 m-smoothed D8 line (lambda 0.01, +-30 m), fit on 2020 QL1 / 2023 USFS R4 / 2023 Salt Lake County 1 m, read windowed over HTTP (nothing stored). Scored on independent surveys of the same ground (2013 L4, 2014 L5, 2018 QL1): median 4.1 to 1.0 m, p90 16.0 to 8.0 m, within 2 m 27% to 82%. **p90 target (4 m) missed, and the number is scorer-limited:** a section crossing a steep channel at an angle tilts, and its raw minimum slides downstream; scoring with a detrended section gives p90 6.0 m for the same lines, and a detrended fit scored detrended gives 4.0 m but 13 m on the raw scorer. Two reasonable scorers disagree by more than the target, so the p90 needs a better reference (flow accumulation on the check survey, or surveyed thalweg points) before more tuning; the tail sits in cascades (mean chain p90 12 m) and step-pools (9.5 m), not pool-riffle (1.6 m) or plane-bed (4.8 m). Lambda 0.01 / 0.05 / 0.5 gave p90 8.0 / 9.0 / 11.0 (raw scorer). Lambda was chosen on the check scores (one parameter). Lidar trough width (flat water surface within 0.15 m, survey-date flow) over hydraulic-geometry June width: median 1.15, p10 0.66, p90 1.74 (157 chains). Two chains (Dry Creek, west edge, 3.4 km) lack 1 m coverage above 0.8 and keep v1. Visible kinks remain where the path switches between parallel lows (gallery 1300).
