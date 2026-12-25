# Layer: Rivers and streams (`water-rivers`)

**Maturity:** M2 (Prototype). Network product v2 baked (`$STW_DATA/derived/water-rivers/bake/v2`); the first live creeks draw in `apps/stw` behind `--rivers` (water-rivers-0004).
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

Engine product (`tools/bake_segments.py`, `$STW_DATA/derived/water-rivers/bake/v2/`, format `stw.water-rivers.segments/2`, 17.8 MB; /1 in `bake/v1` for older branches): `rivers.json` (anchor, cell grid, reach table, mouths, checkpoints, provenance), `segments.f32` (64 B per segment: plane endpoints, ellipsoidal surface heights, half width, depth, velocity, Froude, reach, slope; /2 adds chainage at the first endpoint, continuous along each chain across joints and reaches, the bed code and the chain id), `cell_start.u32` / `cell_items.u32` (64 m cells, each listing the segments within half width + 32 m). Lidar-snapped chains (v2) replace their reaches; every other reach wet on 21 June keeps its v1 line, smoothed over 30 m, with its surface from the 10 m DEM made monotone. Heights go through terrain's datum chain (NAVD88 + GEOID18, NAD83(2011) to ITRF2014 at 2020.0). Plane: every vertex is the ECEF point projected orthographically on the tangent plane at the anchor (40.65 N, 111.85 W); queries project the same way, so CPU and GPU agree by construction.

CPU (`stw-water-rivers`, `src/lib.rs`):

```rust
pub struct Reach { pub rid: String, pub dn: i32, pub source: String,          // "lidar-v2" | "d8-v1"
                   pub q_m3s: f32, pub width_m: f32, pub depth_m: f32, pub velocity_ms: f32,
                   pub froude: f32, pub bed: Bed, pub slope: f32 }
pub struct ChannelSample { pub reach: u32, pub segment: u32, pub surface_h: f64,  // ellipsoidal
                           pub depth_m: f32, pub half_width_m: f32, pub across: f32,  // -1..1 bank to bank
                           pub velocity_ms: f32, pub dir: [f32; 2] }
impl Rivers {
    pub fn channel_at(&self, p: DVec3) -> Option<ChannelSample>;          // ECEF, inside the wetted width
    pub fn distance_to_water_m(&self, p: DVec3, max_m: f64) -> f32;       // signed, negative in water
    pub fn coverage(&self, p: DVec3, footprint_m: f64) -> f32;            // footprints up to 45 m
    pub fn mouths(&self) -> &[Mouth];   // Mouth { reach, lat_deg, lon_deg, surface_h, q_m3s, body }
}
```

Depth across the channel is parabolic with the reach's mean depth (1.5 x mean at the centreline); velocity follows u ~ d^(2/3) scaled to hold the section discharge. The world date is fixed (21 June) until discharge v2 (0006) adds `SimTime`.

CPU, regenerated valley river (`src/planform.rs`, [ADR 0114](../../docs/decisions/0114-natural-valley-river-and-wetland.md)), used by `wetland` (its wet field) and `apps/stw` (which runs it at start):

- `Rivers::naturalize(ground)` replaces the baked valley segments by the generated course and fills `Rivers::natural: planform::Planform { course, oxbows, marsh }`. It is empty before the call and with `STW_WETLAND=0`. `ground(e, n)` returns ellipsoidal metres.
- Coordinates are metres in the bake's tangent plane. `Rivers::plane_axes() -> planform::Plane { anchor, east, north }` gives that plane in ECEF, with `project(p) -> (e, n)` and `geodetic(e, n) -> (lat, lon)` in degrees.
- `CoursePoint`: water surface `h` (ellipsoidal m, never rising downstream), `half_width` (m), `bend` (curvature x half width, no unit, positive where the river turns left), `chain` (m along the course), points about 6 m apart.
- `planform::Oxbow`: a cut-off loop as discs `(e, n, half width)`, level `h` (ellipsoidal m), `fill` 0 (open water) to 1 (silted up). These are candidates: `wetland` drops loops that would climb a bluff and may raise `h`. For the pools that are drawn ask `distance_to_water_m`.
- `Planform::marsh: Option<MarshMap>` comes back from `wetland`: at (e, n) the distance to still water (m, negative inside) and the share of ground its plants or bare mud take (0 to 1), `None` outside its map. `distance_to_water_m` and `marsh_cover(p)` (used by `grass`) read it. Order at start: `naturalize`, then `WetField::build`, then attach `marsh`, then hand `Rivers` to its readers; an earlier reader misses the pools.
- Not to change without `wetland`: the plane, the sign of `bend`, ellipsoidal heights, upstream-to-downstream order. A changed course moves banks, marsh and every plant kept out of the water.

GPU (`shaders/river_surface.slang`, descriptor set 2 of `water.surface`, called from water-lakes' fragment where lake coverage < 1, ADR 0033 review notes): `river_at(pos_rel_camera, footprint_m) -> RiverSample` (coverage, surface_h, depth_m, velocity, s_up, s_cross, azimuth, body_row, reach) and `river_coverage(pos_rel_camera, footprint_m)`, reading the same segment and cell buffers. The slope variance in it is a labelled placeholder (0.004 + 0.03 Fr^2) until 0004 fits it. Footprints above 45 m (sqrt(2) x the 32 m cell pad) are clamped; the B1 to B2 coverage line comes from a coverage pyramid (0005). One region-wide grid instead of per-terrain-page lists: the whole region is 14.2 MB, inside the 16 MB VRAM budget, so paging can wait for a second region.

Guarantees: (1) the water surface never rises downstream along a reach chain; (2) every value is a pure function of (world build, reach id, `SimTime`), discrete choices from integer hashes of (reach id, segment index); (3) coverage aggregated over a footprint equals wetted area / footprint area within 1% (the line and the ribbon agree; tested per reach at a 16 m footprint); (4) the network is connected: every wet reach drains to a mouth (lake, grid edge or the Jordan); a tributary ends on its receiving channel's line and surface, except at junctions that would need a rise above 2 m (filled pits; 62 of 2,011, listed in `rivers.json`); (5) the flow animation is periodic in `SimTime` with the 2,048 s rebase, so the reverse Dive reproduces it.

## Budgets

- **GPU time:** inside the shared `pass.water` (0.4 ms, ocean spec, a sub-line of Material resolve): rivers <= 0.15 ms p99 at the worst Dive point (B4 beside Big Cottonwood, water 30% of the screen; bottom-up estimate under 0.1 ms, research 10 section 4.2). Ribbon geometry inside Culling + visibility buffer: <= 0.05 ms. Segment-list generation for newly resident pages inside Generation: <= 0.02 ms. Total <= 0.22 ms, measured in water-rivers-0005. Most Dive frames have no river pixels.
- **VRAM:** 16 MB: segment lists for resident pages (about 2,000 wet reaches near the camera x 100 segments x 32 B = 6.4 MB), two 256^2 generated noise tiles (1 MB), reach table (under 1 MB), margin.
- **Disk:** product v1 609 MB of intermediates (`acc.npz` 350 MB, DEM and conditioned DEM 150 MB, `reaches.gpkg` 54 MB). The engine needs only the reaches and segment lists: target under 50 MB for the region.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `rivers.network_match_m` (data accuracy): distance from NHD perennial flowlines in the mountains (DEM >= 1,600 m, unburned) to the network | offline, `build_network.py validate` | median <= 12 m (NHD's own accuracy), p95 <= 60 m | **median 10.1 m, p90 47 m, p95 120 m** (29,542 points); named creeks median 9.6 m, p95 69 m |
| `rivers.centerline_err_m` (data accuracy): centreline vs the 1 m lidar thalweg, wet reaches | offline, `validate_lidar.py`, 3 lidar tiles | median <= 1.5 m, p90 <= 4 m | v2 (0003, 158 wet chains, 137 km, owner-view and Olympus canyons): **median 1.0 m, p90 8.0 m, 82% within 2 m** vs independent surveys (2013/2014/2018), 23,741 points; v1 on the same sections median 4.1, p90 16.0. Median PASS (accepted). p90 open until there is an independent thalweg reference (scorer-limited, see Log). With the 22 m final smoothing (0002): median 1.0 m, p90 8.0 m, 78% within 2 m |
| `rivers.gauge_area_err` (data accuracy): drainage area at gauges vs USGS | offline | all within 5% | 9 of 10 within 1.7%; City Creek -11.3% (FAIL) |
| `rivers.q21_err` (data accuracy): late-June discharge vs gauges, leave one out | offline | median abs <= 30% | **41%** (FAIL) |
| `rivers.width_err` (data accuracy): width vs USGS measurements, leave one site out | offline | median abs <= 25% | **20%** |
| `rivers.surface_monotone` (physics): water surface rises downstream | every reach chain, CPU | 0 violations | Within chains: **0 rising steps** (v2 lidar chains, 63,012 steps; baked product, 151,199 steps; 32 segments rise up to 1.7 cm in ellipsoidal height, which is the geoid slope under a level orthometric surface). Junctions: 62 of 2,011 left as breaks where holding continuity would lift a tributary more than 2 m (Bingham pit and other priority-flood fills; 2 in the owner-view canyons, 2.1 and 2.2 m) |
| `rivers.coverage_consistency` (consistency contract): rendered water area of a reach from 10 km (line) vs 300 m (ribbon), same footprint | `bench/scenes/rivers/lod-pair-jordan`, `lod-pair-bcc` | <= 2% area, <= 0.5 8-bit levels luma step (ADR 0010) | not measured |
| `rivers.standing_wave_lambda` (physics): dominant wavelength of the stationary surface pattern vs 2 pi v^2 / g, and no stationary pattern where v < 0.23 m/s | CPU field statistics | within 10% | not measured |
| `rivers.temporal_coherence` (0012) | Fixed 1080p rapid, drop, glide clips, 50 Hz | Reduce peak D2 / median | 1.289/3.133/1.712 to 1.107/1.226/1.268. Mean D2 increased in whitewater. See [motion checks](../../docs/research/running-water-0012.md). |
| `water.rivers` prototype p99 (0012) | L40S at 1080p, 248 measured frames per view, trial 18 | <= 0.15 ms | 0.2220/0.1116/0.1145 ms rapid/drop/glide. Rapid misses slice. Reference GPU untested. |
| `pass.water` rivers share, GPU ms p99 | `bench/scenes/rivers/bcc-bank` (new), `valley-flyover` | <= 0.15 ms (+0.05 geometry) | **0.129 ms p99, 0.126 p50** (`water.rivers`, temporary own pass, full screen, L40S, 1080p, exclusive lock, SM clock >= 90% of peak in 81% of samples), bank of Big Cottonwood Creek, `tools/river_shots.sh` |
| `rivers.coverage_cpu_gpu` (consistency): GPU `river_coverage` vs CPU `Rivers::coverage_plane`, 16,272 points across 2,256 segments | `rivers-probe` | <= 1e-3 | max 8.2e-5 at 8 m footprints, 3.9e-4 at 2 m, **1.3e-3 at 0.5 m** (9 of 4,068 points over 1e-3: f32 camera-relative positions 3 km out move an edge by about 0.2 mm, and coverage moves 2 per metre at 0.5 m); depth 1.9e-4 m, surface 3.8e-4 m |
| `rivers.far_lines` (consistency): owner view, creek pixels in the coverage debug (continuity of sub-pixel creeks) | `tools/far_shots.sh` | continuous lines, no dashes | **1,069 px** with the elliptic footprint (0009), was 219 with the isotropic one; visually continuous except where terrain hides the channel |
| `rivers.shimmer` (ADR 0010 rule 10): temporal second difference d2 on water pixels, 2 s 30 deg pan 60 m above the creek | `tools/bcc-pan.path.toml` | no worse than the terrain under it | d2 2.56 with rivers vs 2.53 without (+1%); share over 8 levels 5.8% vs 5.5% |

Realism (from M3, after the human validation study): photo-matched views of Big Cottonwood and Mill Creek from the canyon roads and of the Jordan from a bridge (evaluation only, `bench/references/`), compared on water-class pixels.

## Reference material for evaluation

- USGS gauge records and channel measurements (above); NHDPlus HR; 3DEP 1 m lidar thalwegs (held out per tile when used to fit).
- Photographs of the canyon creeks and the Jordan at late-June flows (to collect; `docs/needs-you.json` if the owner should take them).
- Papers: research 10 references (Montgomery and Buffington 1997, Grant 1997, Leopold and Maddock 1953, Vlachos 2010, Yu et al. 2009).

## Open questions

1. Natural Jordan flow (40 m^3/s, UNVERIFIED) and the climate shift from the 1931 to 1989 gauge years to 1991 to 2020.
2. Natural valley-floor courses of the piped creeks (GLO plats).
3. The ADR 0033 requests: water-lakes confirmed the body kind, mouths and the `river_at` hook; terrain (bed below the water) and ecology (distance to water) still need their owners.
4. `rivers.centerline_err_m` p90: needs an independent thalweg reference (flow accumulation on the check survey, or surveyed points) before more tuning.
6. The Jordan reaches the lake-level flats as several flood-order paths that each carry the full flow; the bake keeps one mouth per (body, discharge) cluster within 1 km (21 dropped). The delta itself needs real distributaries (0007).
5. Do rivers get ribbon clusters through `terrain`'s cluster machinery (a second height provider, as ocean Open question 2 asks) or their own simple ribbon meshes? Proposal: own ribbon meshes per page at M2 (a few thousand triangles), revisit if water-lakes gets the height-provider hook.

## Moving water prototype (water-rivers-0012)

The v2 bake stays unchanged. The renderer packs section travel time into
spare bits of the bed code at upload. The cell lists gain an 8 row and
8 column mask prefix per occupied cell. Consumers must build set 2 via
`RiverBuffers::new`. The visual surface integrates foam travel over reach
changes, scales rollers by depth, varies sediment optics by regime and
adds refracted submerged gravel. `RiversGpu::new_with_stones` accepts the
optional stone material mask. `set_obstacles` refreshes the wake map from
the matching absolute ECEF centres and long radii. On near steep steps
the same raster pass draws a second set of instanced ballistic sheets and
spray. `STW_RIVERS_DEBUG=3` highlights the detached sheets.

See [references, coefficients, camera paths and limits](../../docs/research/running-water-0012.md).
The older calibration table below describes the baseline.

## Live pass (water-rivers-0004, temporary)

`water.rivers` (`src/pass.rs`, `shaders/rivers.slang`) is a full-screen raster pass of its own, registered before water-lakes' `water.surface` and `atmosphere.composite` (timing group `water`), on only with `--rivers`. It reads `vis.depth` and the light sun-visibility image, reconstructs the ground point, asks `river_at` (set 2, `river_surface.slang`) for coverage and channel state, and blends premultiplied over `color.hdr`, so the terrain already drawn there is the bed seen through the water. It is temporary: when both passes are measured, water-lakes folds `river_at` into its fragment (agreed with water-lakes, river body row 31) and this pass goes.

What it draws: Cox-Munk glint and mean Fresnel sky reflection (shared `water_surface`), standing waves bed-locked at l0 = 2 pi D F^2 / (1 + F^2 / 3) (none below 0.23 m/s), two flow-map short-wave octaves, whitewater from the dissipation rate g S U, upwelling from the late-June creek optics, wet bed at 0.6 of its dry radiance (Twomey, Bohren and Mergenthaler 1986). A height test keeps water off grass, trees and anything standing more than 0.3 m + 1 footprint above the water surface.

Coverage is the box-filter sum, clamped, raised to the capsule union where the footprint is under the half width: segment boxes leave thin wedges on the outer side of every bend, seen as seams across the creek in the first live renders; round joints close them (CPU and GPU, test `capsule_closes_bend_wedge`).

Surface model (water-rivers-0010; sources and derivations in [docs/research/creek-surface-optics.md](../../docs/research/creek-surface-optics.md)):

| Quantity | Model | Source | Status |
|---|---|---|---|
| Slope variance along the flow | (0.025 (1 + F^2/3) / F)^2 (rms slope (sigma/D)(1 + F^2/3)/F^2 with sigma/D = 0.025 F), F clamped to 0.3 to 1 | Muraro 2021 Eq. 6, Horoshenkov 2013, Dolcetti 2016 | form sourced; sigma/D line UNVERIFIED for cobble beds |
| Across the flow | 0.75 x along | Dolcetti 2016 (0.5 to 1) | estimate |
| Short waves and boils | 0.001 per axis | below the flume probe spacing | UNVERIFIED |
| Standing wavelength | 2 pi D F^2 / (1 + F^2/3), local depth and speed | Muraro 2021 | sourced |
| Whitewater onset | g S U = 0.02 W/kg | Ulseth 2019 | value UNVERIFIED |
| Whitewater cover | 1 - exp(-(eD - 0.02)/0.4); x 0.15 on plane beds (S < 0.02) | fit to Dufficy 2024; Montgomery and Buffington 1997 classes | fit ours; plane-bed factor UNVERIFIED |
| Foam albedo | 0.38 | Richards and Moore 2011 via Dufficy 2024 | sourced |
| Water colour | 3.3 NTU: Rrs 0.0064 / 0.0125 / 0.0048, a + bb 0.59 / 0.37 / 0.73 per m (R, G, B) | Water Quality Portal; Pope and Fry 1997; Kirk 1984; Lee 2002 | IOP split UNVERIFIED |
| Wet bed | 0.6 of dry | Twomey 1986, Lekner and Dorf 1988 (0.54 to 0.61) | sourced |


Known gaps seen live: grass grows in the channel and hides the creek from the bank (ecology, ADR 0033 point 2: no grass where `distance_to_water_m` < 0); from the owner view the valley creeks are sub-pixel and dashed where the coarse terrain stands above the water surface (terrain, ADR 0033 point 1: keep the bed below the water).

## Log

- 2026-12-12: spec written and network v1 built (claude-agent-rivers, water-rivers-0001). Research 10. Network: 14,969 reaches, 5,729 km, 1,722 km wet on 21 June; drainage area at gauges within 1.7% (9 of 10); mountain match to NHD median 10.1 m; centreline vs 1 m lidar median 4 m, p90 19 m (M2 must snap); late-June Q regression 41% LOO; width 20% LOSO. Found: NHD codes the Surplus Canal and Goggin Drain as artificial paths, which carried the whole Jordan west in the first build (excluded by name). Proposed ADR 0033 and the merge of `water-flow`. Tasks water-rivers-0002 to 0008. M0 to M1.
- 2026-12-12: network v2 centrelines (claude-agent-rivers, water-rivers-0003), `tools/snap_lidar.py`, output `$STW_DATA/derived/water-rivers/v1/v2/centrelines_v2.gpkg` (3D lines, z = water surface). Box 430000 to 447500 E, 4485000 to 4500000 N (Big and Little Cottonwood, Bells, Ferguson, Mill B, Broads, Dry Creek). Viterbi over 1 m cross-sections every 2 m of a 30 m-smoothed D8 line (lambda 0.01, +-30 m), fit on 2020 QL1 / 2023 USFS R4 / 2023 Salt Lake County 1 m, read windowed over HTTP (nothing stored). Scored on independent surveys of the same ground (2013 L4, 2014 L5, 2018 QL1): median 4.1 to 1.0 m, p90 16.0 to 8.0 m, within 2 m 27% to 82%. **p90 target (4 m) missed, and the number is scorer-limited:** a section crossing a steep channel at an angle tilts, and its raw minimum slides downstream; scoring with a detrended section gives p90 6.0 m for the same lines, and a detrended fit scored detrended gives 4.0 m but 13 m on the raw scorer. Two reasonable scorers disagree by more than the target, so the p90 needs a better reference (flow accumulation on the check survey, or surveyed thalweg points) before more tuning; the tail sits in cascades (mean chain p90 12 m) and step-pools (9.5 m), not pool-riffle (1.6 m) or plane-bed (4.8 m). Lambda 0.01 / 0.05 / 0.5 gave p90 8.0 / 9.0 / 11.0 (raw scorer). Lambda was chosen on the check scores (one parameter). Lidar trough width (flat water surface within 0.15 m, survey-date flow) over hydraulic-geometry June width: median 1.15, p10 0.66, p90 1.74 (157 chains). Two chains (Dry Creek, west edge, 3.4 km) lack 1 m coverage above 0.8 and keep v1. Visible kinks remain where the path switches between parallel lows (gallery 1300).
- 2026-12-12: crate `stw-water-rivers` and the engine product (claude-agent-rivers, water-rivers-0002). `tools/bake_segments.py` writes 155,467 segments, 4,361 reaches (158 lidar-snapped chains, 4,203 D8 reaches), 1,642 km, 6.38 km^2 wetted, 14 mouths, 14.2 MB (sha256 of segments.f32 0332b706...), byte-identical across rebuilds. Tests (`cargo test -p stw-water-rivers`, 5 pass): the plane in Rust matches the baker's to 1 mm at the checkpoints; every sampled segment midpoint is in water at its own surface height; a reach's coverage integrated at a 16 m footprint equals its wetted area within 1%; cell queries equal brute force over all segments up to the 45 m footprint limit (64 m failed: a rotated box reaches f / sqrt(2), so the limit is sqrt(2) x pad, fixed); coverage integrates to length x width for one segment at 0.5 to 60 m footprints. Final smoothing for close views: sharp turns (over 45 deg between 10 m steps) 4.3 to 1.5 per km with a 22 m moving average instead of 10 m, median error unchanged (1.0 m), within 2 m 82% to 78%, p90 8.0 m; a tube-constrained smoothing (Gaussian, projected back within 0.25 to 0.5 x width of the snapped path) made more kinks (2.8 to 48 per km at 30 deg / 2 m), because the projection copies the raw path's jaggedness, reverted. Junction surfaces: first bake interpolated D8 end heights linearly over 500 m reaches and lifted 761 tributaries, up to 116 m; now the surface is the 10 m DEM along the smoothed line, monotone, and lifts above 2 m are left as breaks (62). Tributary ends now bend into the junction over their last 40 m instead of jumping straight onto the main line (gallery 1330, Mill B South Fork). Still visible close up: short straight steps where the Viterbi path crosses between parallel lows (Little Cottonwood at 433440 and 433560 E, Bells at 432255 E), for 0004 to handle (a trough-continuity term in the path cost). The CPU vs GPU `river_coverage` check (within 1e-3) is not run yet: the module compiles with slangc 2026.23.1 locally, and the GPU comparison runs with the first pod session of 0004.
- 2026-12-12: first live creeks (claude-agent-rivers, water-rivers-0004). `water.rivers` temporary pass behind `--rivers` (see Live pass). On the L40S at the bank of Big Cottonwood Creek: 0.129 ms p99 (target 0.2). CPU vs GPU coverage within 4e-4 at 2 m footprints and coarser, 1.3e-3 max at 0.5 m (f32 positions). Shimmer on a 2 s pan: d2 on water +1% over the terrain alone. Found live: segment boxes left seams at every bend (closed with a capsule union); without a height test, water painted grass and trees in the channel (fixed); grass in the channel and the dashed far creeks need terrain and ecology (ADR 0033). Gallery 1400, 1401. M1 to M2.
- 2026-12-12: far creeks (claude-agent-rivers, water-rivers-0009). terrain-0036 measured terrain against the water surface and showed the height-test tolerance (0.3 m + 1 footprint, about 0.25 of terrain's cell at 4 px per cell) already covers terrain's trough error (p95 0.06 to 0.19 of the cell); ADR 0033 point 1 was revised accordingly (lead decision). The dashes came from the footprint: at grazing views a pixel covers 1 / sin(elevation) more ground along the view, and an isotropic footprint point-samples thin creeks along it. `river_at_fp` now takes an elliptic footprint (major = minor / sin elevation along the view, `river_pixel_footprint`); each segment sees the box of the ellipse's extents along and across it, so the area identity holds exactly (test `elliptic_footprint_integrates_to_area`). Owner view: creek pixels 219 to 1,069, continuous lines (gallery 1420). CPU vs GPU for elliptic footprints max 8.2e-4 (0.5 x 8 m) and 1.8e-4 (2 x 40 m). Bank view `water.rivers` 0.143 ms p99 (L40S, was 0.129 to 0.152 across runs). Pan shimmer unchanged (d2 on water 2.558, 0004 2.558; the pan looks down at 40 degrees, where the footprint is nearly round). `STW_RIVERS_ANISO=0` restores the isotropic footprint for A/B.
- 2026-12-12: measured creek surface (claude-agent-rivers, water-rivers-0010). The placeholders are replaced by sourced models (table under "Live pass", research note docs/research/creek-surface-optics.md). Bug found and fixed on the way: dividing km-sized plane coordinates by a scale that follows the local speed (whitewater cell, and since 0004 the standing-wave wavelength) puts neighbouring pixels thousands of noise cells apart, i.e. per-pixel speckle and shimmer. Wavelength is now per segment and the whitewater cell a fixed 0.5 m. Results (L40S): `water.rivers` 0.142 ms p99; 40 degree pan d2 on water 1.015 (0009: 2.558; terrain alone 2.70); grazing pan creek d2 2.372 (0009 2.232, isotropic 4.10). At the canyon mouth the product gives S 0.057 and eD 0.79 W/kg, so the Dufficy fit draws about 85% whitewater (gallery 1421); plausible for a step-pool reach at peak runoff, unverified for this one, needs a reference photo. Known gaps: seams at segment joints (the flow direction rotates the km lever arm; needs an along-channel coordinate in the product), whitewater advection pops every 8 s (single-phase), no riffle bands (same coordinate).
- 2026-12-12: whitewater rework (claude-agent-rivers, water-rivers-0010, branch water-rivers/0010-whitewater-field). Product /2 (`bake/v2`): chainage, bed code, wave and step cycles per segment; standing-wave phase is now continuous across joints (error at most 0.008 cycles). Whitewater is a local aeration fraction shaped by step spacing (roller 4.7H, jump tail), drawn bimodal: three streak octaves thresholded at the fraction, which keeps the mean, and fading to the fraction itself at the far field. Calibrated with the numpy twin `tools/aeration_calib.py`: BCC canyon mouth 0.25 white, low-flow step-pool 0.14, far minus near at most 0.012. Domain check: the Dufficy 2024 fit is a reach average that includes partial aeration, sampled at Q 0.6 to 3.4 m3/s; BCC late June (gauge 10168500, 1931 to 1989 medians) is 4.2 to 6.3 m3/s, so this is an extrapolation. L40S: water.rivers p99 0.191 ms; 40 degree pan d2 water 0.788 (off 2.75); grazing creek d2 ell 2.297 (0009 2.232, off arm 1.577). Four attempts (smooth field, wobble, two octaves, three octaves) in experiments.jsonl. Open: foam patches are hard-edged flat white blobs, not soft streaks with internal texture like the reference (bcc_hurley_2008-07).
- 2026-12-12: soft whitewater (claude-agent-rivers, water-rivers-0010).
  - Soft translucent foam (exp transfer whose thresholds keep the mean), albedo 0.25 to 0.5 by cover, and a prefiltered albedo weight (near/far within 2%).
  - Lace on the middle and fine octaves; where they are under 2 px it is replaced by its density, modulated by the coarse octave. Drawing it on the coarse octave reads as contour lines (runs 5 to 7).
  - L40S: water.rivers 0.196 ms p99, grazing creek d2 2.287.

- 2026-12-12, water-rivers-0012. Tested 10 release cases and 24,408
  GPU probe points, unchanged probe aggregates including the inherited
  0.001304 maximum error. Live gallery clips flow-24-drop, flow-20-rapid
  and flow-21-tributary. Near-mask optimization improved the three p99
  comparisons against the v2 baseline. The rapid remains over budget.
  Quick bench determinism passed, clock check invalid. Retain as prototype.

### Shared reflection test, 0017

With STW_LAKES_SCENE and the lake raster loaded, low-agitation reaches
wider than 3 m start to reflect visible banks, with full weight at 8 m.
Four depth projections, a horizon fallback and edge fading keep this
local. Geometry outside the screen is missing. The lake owns the HDR
copy. See ADR 0049 and water-lakes/tools/river-bend.path.toml.

On the 8 s Jordan path at 1080p with clouds, L40S, per-pass profiling
and median P0 clocks of 2520 MHz, river GPU p99 rose from 0.1805 to
0.1904 ms. The scene copy cost 0.0272 ms p99 in the enabled arm.
Both exceed the 0.15 ms river target. Three wall intervals in each
run exceeded 33.33 ms. These are local experiments only.

### 2026-12-13, 0013 experimental local surface and sediment

See [reference review](../../docs/research/water-motion-0013.md) and
[ADR 0049](../../docs/decisions/0049-surface-runoff.md). Use
`--rivers`, `STW_RIVER_BLOCKS=40.622750,-111.75493`,
`STW_FREE_SURFACE=1` and the existing `tools/bcc-rapid.path.toml`.
Set `--clock-rate 1` for motion. Debug 4 indicates visible mesh in red,
hidden mesh in green and fallback in blue before tone mapping. This is
one static 25.6 m patch with a margin, even when the camera travels.
The fallback remains active outside the patch. The optional inlet
takes the first moments of local runoff flux. The downstream mixing strip
ends at 9 m and does not update the river network.

| L40S, headless 1080p rainy approach | Baseline 130 | Candidate 134 |
| --- | ---: | ---: |
| Water group p99 ms | 0.254 | 0.281 |
| Total GPU p99 ms | 11.233 | 10.542 |
| Wall p99 ms | 26.010 | 21.000 |
| Wall intervals over 33.333 ms | 4/798 | 3/861 |

One exclusive run per arm, before the later forest integration. Candidate
median P0 clock 2520 MHz, one of 123 samples above 20% utilization was
below 90% clock. The timings are provisional. Both miss the 10 ms gate.
The grouped water time does not isolate the 0.15 ms river slice. The
quick run reproduced the three paths but failed its clock check.

### 2026-12-13. Subsurface air trial 0014

Under breaking surfaces, combine attenuation and scattering from bubbles
with the existing water column and suspended fines. The static obstacle
wake is sampled upstream along local velocity. This approximates a short
residence time without particle history. Keep the separate surface foam
and bed transmission. The initial overly broad trial raised the foreground
bright fraction from 7.9% to 16.4%. Stronger wake selection reduced it to
8.2%. [Reference review and limitations](../../docs/research/water-sky-0018.md).
Cloudy sky inputs follow [ADR 0055](../../docs/decisions/0055-water-sky.md).

2026-12-13, water-rivers-0015. Shared launch offsets for travelling sheet and rebounding spray, plus secondary airborne fragments. At pose 300 of the steep reach, x 530..759 and 55 rows from y 620, the 5th to 95th percentile x span of bright neutral pixels increased from 109 to 167 px. Blue above 155 and RGB range below 20. This includes rock, not a measurement of discharge. L40S cloudy 1080p 333/334 had variable clocks, 69.66/70.12 FPS, GPU p99 11.67/11.44 ms and worst frame 83/89 ms. Ten unit tests passed. The reference gate remains open.

2026-12-13, water-rivers-0016. Under proposed ADR 0078 the renderer takes air_velocity in ECEF m/s. Impact mist follows that wind. Four stone proxies per fall divert splash. A static 16-byte record per segment carries impact position, decay, incoming and local bubble source. Plume displacement needs the opt-in local mesh. See docs/research/water-motion-0013.md for the cameras and diagnostic. Twelve river tests, 55 app tests and three deterministic paths passed. L40S quick timing invalid due to clock_never_warm and clock_not_ok. Open issues include mid-flight rock interception and a pale strip beside the pool.

2026-12-13, water-rivers-0017. Proposed ADR 0079 adds optional terrain profiling at river construction. Large drops sample the centreline and bisect the first intersection with terrain or receiving water. A thin film spans steep portions of the ordinary bed where the local mesh can dip below terrain. Baseline and new fixed 1080p cliff camera, L40S 366/367, water p99 0.160/0.172 ms and frame GPU p99 10.79/10.83 ms. Exploratory, varying clocks. The 13 river and 55 app tests passed on the regular network. See docs/research/water-motion-0013.md for the rejected fivefold discharge experiment and the adverse upstream grade at the dam.

2026-12-13, water-rivers-0018. Sample the bed across the lip and use the same discharge distribution for the sheet, fragments and splash. Project displaced geometry. Late airborne mist increases coverage between strands. The 21.7 m stress test shows 93 to 132 px lower fan span. The wall behind the free jet lost a spurious second curtain. See docs/research/water-motion-0013.md. Original pre-waterfall 325 binary vs this version, 1080p fixed cliff, L40S runs 378/379, 81.47 to 79.65 FPS, GPU p99 10.50 to 10.79 ms, water p99 0.156 to 0.174 ms. Exploratory only, clocks varied. The 14 river and 55 app tests passed.

2026-12-13, water-rivers-0019. Carry impact aeration across the receiving shelf, vary crest height by estimated brink depth and reduce opacity of low-flow strands. The four-row edge step on the ledge went from 50.43 to 15.54 in the matched pose sequence. Standalone capture 388 measured 22.60. The low-flow control still has excessive pale spray. L40S 389/390 relative to pre-waterfall 325 averaged 80.03/79.82 FPS, water p99 0.161/0.178 ms and frame GPU p99 11.02/10.80 ms, variable clocks. All 14 river and 55 app tests passed.

2026-12-13, water-rivers-0020. Local free mesh carries distance from the upstream landing. A moving wave and a depression at the toe deform the surface. Global optics use a limited bubble cloud below impact. The fall no longer dissolves metres above the target. See docs/research/water-motion-0013.md. 15 river and 55 app tests passed. L40S fixed pool runs 397/398 GPU p99 8.98/9.01 ms, water p99 0.249/0.330 ms. Clocks varied. Keep timing open.

2026-12-13, water-rivers-0021. Wet rock around landed spray using a depth-reconstructed film with a grazing sky term. Affected bank mean RGB fell from 99.78 to 86.61, dry control 109.97 to 109.66. See docs/research/water-motion-0013.md. Rebuilt b7772724 vs new 1080p pool, L40S 403/404, water p99 0.340/0.349 ms and frame GPU p99 9.09/9.06 ms. Clocks varied. All 15 river and 55 app tests passed.

2026-12-13, water-rivers-0022. Keep a distant curtain proportional to projected span. Distant spray ends at 180 m. At 260 m along channel, 0 to 140 visible rows on the cliff-distance path. Rebuilt b7772724 vs current L40S 410/411 averaged 109.40/108.57 FPS. GPU p99 7.52/7.47 ms, water p99 0.181/0.177 ms, variable clocks. The 16 river and 55 app tests passed.

2026-12-13, water-rivers-0023. Resolved cliffs now carry the local landing tangent and normal speed in a 176 byte instance. Mist rolls along the pool while rocks redirect intercepted parcels. Medium range (65 to 180 m) keeps the 48 mist quads in place of 128 small splashes, 1926 to 1446 vertices per instance. See water-motion-0013 for limits and reference comparisons.

2026-12-13, water-rivers-0024. Reuse the depth projection of the splash film to darken the cliff beneath resolved drops. Gravity streaks fade by screen footprint. At 14.59 EV a side patch dropped from 94.0 to 64.2 mean RGB. A dry control stayed 113.1. The film estimates present wetness only.

2026-12-13, water-rivers-0025. Scale launch by lateral discharge, then stretch detached packets on the velocity axis and allow scatter to both sides. Same vertex count. Mean horizontal intensity difference in the fixed side profile rose from 2.50 to 3.23 per pixel. Evening views reveal an unresolved mismatch between the sunlit jet and the shaded channel.

2026-12-13, water-rivers-0026. Extend the weight of light.sun_vis behind a jet over 1.5 times its drop, capped at 12 m. This is a terrain-proximity approximation. At long gaps the projected background cannot reliably predict the jet's illumination. Compare 468 to 469 after shadow warmup. The fixed-exposure vertical brightness jump at two angles fell from 51.5 and 38.9 to 6.9 and 5.4.

2026-12-13, water-rivers-0027. Orient ejection with the receiving bed, stretch ballistic droplets along projected velocity and fade on re-entry. Normal impact power scales fine spray independently of drop height. In the high-flow Wasatch shelf view bright coverage in the 249 by 60 px contact band goes from 48.3% to 54.0%, while the separate standard-flow plunge pool goes from 90.8% to 91.2%. See docs/research/water-motion-0013.md for the camera and thresholds. Mixed light still inherits small shadows from the background cliff.

2026-12-13, water-rivers-0028. For detached sheets on large drops, blend the centre shadow with four nearby samples behind the water. Keep contact, spray and short drops unfiltered. In a side-lit upper jet (499 vs 509, pose 4), 407 to 46 dark blue pixels and six to two groups of eight or more pixels. The main shaded region changed from mean 57.62 to 57.96. At six more resolutions the residual area spans 1.40 to 1.62%. This cannot reconstruct occluders outside the camera. See docs/research/water-motion-0013.md for the measurements and motion caveats.

2026-12-13, water-rivers-0029. Let broken water lose coverage over its turbulent thickness where it intersects rock. Spread its final fade over a packet-dependent arrival interval. In the wide cascade test, across the same 236 frames before and after, median brightness drop across four vertical pixels decreased from 15.41 to 12.63 on the left and 12.57 to 10.98 on the right. The right-hand seam is still visible. See docs/research/water-motion-0013.md for the motion protocol and real Utah references.

2026-12-13, water-rivers-0030. Four terrain contact fractions per tall jet (192 byte instance) advance spray birth at the high bank. Use the across-channel arrival slope to turn the splash back toward the stream. In 517 vs 533 the mean coverage of bright spray in the fixed bank strip rose from 47.48% to 49.34% over 236 frames while downstream coverage changed from 50.22% to 50.18%. This improves placement. Edge contrast still varies along the contact line. See docs/research/water-motion-0013.md.

2026-12-13, water-rivers-0031. Fade mesh displacement where half a channel width loses one to two depths in altitude. The bed film and jet still draw. Afternoon diagonal contrast p90 fell from 94.7 to 69.3, morning rose from 68.0 to 70.3. Bright pool area changed by 0.1 percentage point. See the mesh isolation tests in docs/research/water-motion-0013.md.

2026-12-13, water-rivers-0032. In steep rapids the existing 18 cm waves modulate foam cover. Upwellings scatter through suspended bubbles. On the same rising flight over the wide cliff, mean p90 four-pixel grayscale change at the crest fell from 76.8 to 56.5. Dark area fell from 30.2% to 9.2%. The first variant went too far, to 0.1%. The morning static view did not improve on this contrast measure. See docs/research/water-motion-0013.md for sample windows and video comparisons.

2026-12-13, water-rivers-0033. At load, distribute discharge over eight sampled sill heights by solving for one critical head. In the front view 586 the visible gap over the central rise widened from 17 to 39 pixels near the top. The same region held the lowest mean intensity in 272 of 286 frames in 593. This is an approximation for free overfalls. See docs/research/water-motion-0013.md.

2026-12-24, swarm water-snow. The channel stones that were a study flag now follow the camera along every creek (within 90 m of water, under 150 m above ground, `STW_CREEK_STONES=0` turns them off). `Rivers::wakes` turns stones of 0.2 m and up into the wake map, and where that map exists the statistical foam keeps 0.3 of its cover. Stones within 0.7 of the half width are seated below the hydrographic surface, because the terrain sample there can lie above it: before that, 18 of the 106 stones over 0.2 m radius at Lake Blanche's outlet drop stood entirely clear of the water plane. A blind critic prefers the result to the stoneless creek at three poses (the drop narrowly, after two losses). About 0.11 ms on the L40S at 1600x900, shared GPU, indicative. Still missing: a foam collar, wet band and visible wake at each stone, and foam that starts at a cause.

2026-12-24, swarm water-snow, second step. Much of the white on sunlit creeks was not foam: 26% (creek pose) and 39% (tributary) of the white pixels had no foam source. They were sun glints, hand-sized because the finest drawn wave was 18 cm. Octaves of 5.4 and 1.6 cm share the same slope variance and break them up. The statistical foam moves to the bows and wakes of placed stones instead of lying anywhere. Waves and bubbles are now sampled where the ray enters the water; sampled at the rock behind, they drew streaks down every submerged face. River pass 0.202 to 0.221 ms p50 (L40S, 1600x900, shared, indicative). Open: water shapes (one slanted sheet, no steps and pools), near-black patches on the steep left bank at the creek pose (there before this work).
### 2026-12-24. Pools, riffles and steps (water-rivers-0034, swarm scout-snowwater)

One depth and speed per reach gave foam no cause. `shaders/bedform.slang` (twin `src/bedform.rs`) divides a reach into units from toe to toe at the baked step spacing:

- **Depth and speed:** depth ratio r = 1 + a (6.75 u (1 - u)^2 - 0.5625), speed ratio 1 / r, so each section carries the reach's discharge. Travel time is a closed form that is zero at both toes. The section leans to alternate banks with area and discharge kept within 1%. Pool amplitudes a (1.1 step-pool, 0.95 pool-riffle, 0.75 cascade, 0.35 dune-ripple, 0.25 plane) are estimates.
- **Foam:** the lip speed plus 0.3 of the unit's drop gives F1. The jump breaks between F1 1.2 and 2.6 (undular below about 1.3 to 1.7, Ohtsu et al. 2001), roller 4.7 (y2 - y1), then a trail that decays with bubble rise time. Reach means from the test: BCC canyon mouth in June 0.35, low step-pool 0.11, small pool-riffle 0.003. Measured fully aerated shares on steep mountain reaches run 0.07 to 0.43 (Dufficy, Eaton and Moore 2024).
- **Pattern:** a soft threshold over patches in travel time and eddies of 18, 5 and 2 cm in metres; the mean is kept at any footprint.
- **Advection:** local speed varies 2.6 times within a few metres, which sheared the flow map (2 s period) into chrome strands. Small eddies now live 0.25 to 1 s.
- **Wet margin:** ground up to about 6 to 20 cm above the surface darkens to 0.6 of its dry radiance.

### 2026-12-24. Plants stay dry, foam in strands (swarm water-snow)

The pass compares `vis.depth` with `terrain.depth` (ground and stones, no plants). Where something
nearer was drawn it is a plant, and it takes water only below the waterline, like a stone. Foam
is drawn in strands of 22 cm and 5 cm along the flow and covers at most 0.8, so the densest roller
keeps dark gaps (by eye, UNVERIFIED). Not done: shadows of trees and stones on the water, which still
reads `light.sun_vis` only and glitters in full sun under a closed canopy.

Motion tests need `--time-lapse`: a headless stand has a time step of 0, whatever `--clock-rate` says.

### 2026-12-25. Creeks mirror their surroundings (swarm water-snow)

- The white film over every creek was mostly mirrored open sky, not foam (debug views of the single terms). `scene_light` follows the mirror ray in nine steps from 12 cm to 250 m, halves the last one five times, and takes the colour of the first thing it passes behind. Past the picture's edge the last pixels stand in, except for rays that point steeply up.
- `light.local_sun` (the app's surface resolve, second target): sun left by creek stones and plants. Lakes read it too.
- `canopy_gap`: the mean of that shade within 2 m stands for the open share of the sky. The rest is leaves seen from below (transmission by eye, UNVERIFIED).
- Wet collar and broken foam round creek stones; clearer water and an 8 mm bubble scale between the foam strands; foam thins toward the banks (scout-snowwater).
- The lowland river did not mirror its bank because `water_lakes.scene` ran before `wetland.ground` (the graph holds that pass back until the sky tables exist). The copy now waits for them too. `lighting.local` still runs before the bank is drawn. The regenerated river takes its depth from the cut bed, so segment joints no longer show.
- Blind review: new in all five comparisons. [Creek](../../gallery/2026-12-25/water-snow-08-creek-in-the-trees.jpg), [bank](../../gallery/2026-12-25/water-snow-09-clear-water.jpg).
- Cost (L40S, 1600x900, shared, indicative p50, creek filling the view): 0.331 ms, 0.210 before (0.303 with six steps and no halving). The lowland river filling half the view: 0.269 ms.
- Open: sun flecks lie on the surface as hard white speckles, foam has no torn edge, stones have no bow wave, no reflections of things off the screen.

2026-12-25, swarm one-light (ADR 0145). Foam, water and falls take the sky the terrain leaves them (`light.sky_vis`, binding 9) and the land's own sun table. Water in free fall keeps the cloud's and the mountain's shadow; that last part is not judged in a picture.
