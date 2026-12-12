# Research 10: Flowing water (streams and rivers of the Salt Lake region)

Status: research for `water-rivers` M1 (task water-rivers-0001), 2026-12-12, claude-agent-rivers. Feeds `water-rivers`, and through proposed ADR 0033 `terrain`, `ecology`, `water-lakes`, `ocean` (shared water surface), `lighting-gi`, `sound-water`.

Measured here unless cited: everything under "Measured" comes from `layers/water-rivers/tools/` (`fetch_nhd.py`, `fetch_gauges.sh`, `build_network.py`, `validate_lidar.py`) run on 2026-12-12 against public-domain USGS data; outputs in `$STW_DATA/derived/water-rivers/v1/` (`hydro.json`, `metrics.json`, `centerline_vs_lidar.json`). Numbers not checked against a primary source are marked UNVERIFIED.

Pixel footprints use the engine's 1080p, 60 degree vertical field of view: 935 px per radian, so a pixel at distance D covers D / 935.

---

## 1. Where the streams are

### 1.1 Sources

| Source | What it is | Resolution | Licence | Verdict |
|---|---|---|---|---|
| NHDPlus HR (USGS) | Flowlines from 1:24k NHD plus value-added attributes (drainage area `totdasqkm`, slope, Strahler order, EROM mean flow `qama`) | 1:24k (about 12 m horizontal at NMAS) | public domain | reference and valley-floor guide; describes **today's** plumbing (canals, pipes, re-routed creeks) |
| 3DHP (USGS) | NHD's lidar-derived successor, in production | lidar-derived where available | public domain | not yet complete for HU 1602; revisit (Open questions) |
| 3DEP 1/3 arc-second DEM | Bare earth, about 10 m, NAVD88 | 10 m | public domain | routing surface for the whole region |
| 3DEP 1 m and UGRC 0.5 m lidar | Bare earth, hydro-flattened only for wide water | 0.5 to 1 m | public domain | true channel position (centreline refinement, metric reference) |
| HydroRIVERS, MERIT Hydro | Global 15" and 3" networks | 90 to 500 m | HydroSHEDS licence; MERIT CC BY-NC or ODbL (research 03) | B0-B1 outside the US only |

NHD alone is wrong for this world: in the Salt Lake Valley 545 of 4,471 NHDPlus HR flowlines are canals or ditches (FType 336) and 84 are pipelines (428), and NHD codes the Surplus Canal and Goggin Drain as "artificial paths" (FType 558) because they run through canal area polygons. A first build that trusted FType carried the whole Jordan west along the Surplus Canal (build log, 2026-12-12). City, Red Butte, Emigration and Parleys creeks run in conduits under the city (USGS gauges "1300 South conduits", "Eighth South conduit"). A DEM alone is also wrong in the valley: canals, levees and graded streets capture D8 flow.

### 1.2 Method chosen (built and measured)

1. **Routing surface:** 3DEP 1/3" warped to NAD83 / UTM 12N at 10 m.
2. **Un-human the plumbing cheaply:** cells within about 20 m of an NHD canal, ditch, pipe or a 558 line whose name says Canal, Drain, Ditch, Conduit, Aqueduct, Tailrace, Flume or Pipeline are masked and inpainted by normalized Gaussian convolution (sigma 30, 80, 200 m). This removes both the cut and the embankment so neither captures flow.
3. **Guide the valley floor, not the mountains:** natural NHD lines (460, 558 not human-named) are burned 5 m only where the DEM is below 1,600 m NAVD88 (valley floor and Bonneville benches). In the canyons the network is pure DEM routing, so the comparison with NHD there tests the method instead of copying it.
4. **Priority-flood** (Barnes, Lehman and Mulla 2014, Computers and Geosciences 62) from the grid edges; receivers by steepest descent (D8, O'Callaghan and Mark 1984) except on flats and in filled pits, where the flood order gives the receiver (no parallel-line artefacts on hydro-flattened water). Float64 epsilon 1e-5 m.
5. **External inflow:** the Jordan enters the grid just below Utah Lake with NHDPlus HR's 7,270 km^2 not inside the grid.
6. **Channel initiation:** a constant area threshold A0 chosen so that the D8 drainage density in the mountains (DEM >= 1,600 m) equals NHD's. Slope-area thresholds (Montgomery and Dietrich 1988, Nature 336) are the next refinement.
7. **Lake mouth:** channels stop where the DEM is below the Great Salt Lake's natural level (1,282.3 m, water-lakes Decision 1; its NAVD88 offset is still open there).

### 1.3 Measured

| Quantity | Value |
|---|---|
| Grid | 6,600 x 5,800 cells (66 x 58 km), -112.25 to -111.48 E, 40.40 to 40.90 N; routing 38 s on 4 cores |
| NHD drainage density in the mountains | perennial 0.278, perennial + intermittent 0.374, all channels 1.248 km/km^2 |
| D8 density by A0 | 0.1 km^2: 2.12; 0.3: 1.250; 0.5: 0.95; 1: 0.65; 2: 0.42; 5: 0.24 km/km^2 |
| Chosen | A0 = 0.3 km^2 (all channels, matches 1.248); "wet on 21 June" from 2.3 km^2 (matches perennial + intermittent; intermittent snowmelt channels run in late June) and modelled Q >= 0.01 m^3/s (drops valley-floor gullies fed only by low-elevation runoff) |
| Network | 14,969 reaches (cut at confluences and every 500 m), 5,729 km of channel, 1,722 km (4,544 reaches) wet in late June; rebuild from raw data is byte-identical in `hydro.json` |
| Drainage area at 10 natural-flow gauges vs USGS published | -0.3, -0.2, -0.3, +1.7, -0.1, -0.6, +1.1, -0.2, -0.1% and City Creek -11.3% (the gauge sits at the canyon mouth where a 10 m D8 path leaves part of a side drainage outside; to inspect) |
| `rivers.network_match_m` (mountain, unburned): distance from NHD perennial lines (A >= 0.6 km^2) to the D8 network | median 10.1 m, p90 47 m, p95 120 m, 86% within 30 m (29,542 points every 20 m); named perennial creeks median 9.6 m, p95 69 m |
| Named creeks, whole length | Big Cottonwood median 6.7 m (p95 38), Mill Creek 6.1 (25), Little Cottonwood 5.2 (50), Red Butte 6.8 (50), Emigration 6.2 (36), City 8.0 (37), Parleys 8.4 (74), Jordan 4.3 (7.8, burned) |
| `rivers.centerline_err_m`: D8 centreline vs the 1 m lidar thalweg (lowest point within +-40 m across the line, 1.5 m smoothed DTM), wet reaches only | 3 tiles, 18,069 points: median 4 m, p90 19 m, 60% within 5 m. Mountains 4 to 5 m median (p90 10 to 12 m); valley 8 m |

Reading the numbers: NHD's own positional accuracy (1:24k) is about 12 m, so a 10 m median against NHD does not say who is wrong. The lidar does: the 10 m centreline is 4 to 5 m off the real thalweg in the canyons, half the width of Mill Creek. **At B3 a stream drawn on the 10 m line would sit on its own bank.** M2 must snap centrelines to the 1 m lidar thalweg (task water-rivers-0003); the thalweg search in `validate_lidar.py` is that method's first version. Outside the lidar the 10 m line is the best there is, and it only matters where the camera is close, which on The Dive is inside the lidar.

### 1.4 Reconciling with the Natural Present (ADR 0004)

- **Canyons (above about 1,600 m):** human change is small (roads beside the creek, a few small diversions; Mountain Dell and Little Dell reservoirs on Parleys/Dell Creek must be drained by `data-pipeline`). DEM routing is the natural network.
- **Benches and valley floor:** the natural courses of the Wasatch creeks across the Bonneville benches are mostly still incised ravines (Big and Little Cottonwood, Mill Creek), which the burned NHD StreamRiver lines follow. Where creeks are piped (City, Red Butte, Emigration, Parleys downtown) the inpainting plus routing finds a surface path; it is a plausible natural course, not a measured one. Test: the 1856 GLO survey plats and the 1890s USGS 1:125k "Salt Lake" sheet (research 03), task water-rivers-0007.
- **Jordan River:** keep NHD's present course where it is natural (StreamRiver and the river's own area polygon), reject its canal branches (Surplus Canal, Goggin Drain). The bulk of the channelization came in the 1950s and 1960s, and maps from 1856 show low to moderate migration since (Jordan River Corridor Preservation Study, Saratoga Springs; University of Utah collections, see References). Straightened reaches (meander restoration) are a task (water-rivers-0007), with a meander generator constrained by wavelength 10 to 14 widths and radius of curvature 2 to 3 widths (Leopold and Wolman 1960, GSA Bulletin 71). Beaver dams, oxbows and marsh along the lower Jordan (research 03) are the same task.
- **Natural flow regime:** no diversions, so the canyon creeks reach the Jordan at their full canyon-mouth flow, and the Jordan carries Utah Lake's unregulated outflow (section 2.3).
- **Lidar over water:** bare-earth DTMs carry the water surface or an interpolated trough across narrow creeks, and a flattened surface on wide water (research 03 "hydro-flattening"). So for creeks the terrain already shows a trough at about water level: **the water surface can be drawn on the existing terrain, the bed need not be carved** at M2, only kept below the water by suppressing positive procedural refinement inside the channel (ADR 0033).

## 2. How much water, how wide, how deep (late June)

### 2.1 Discharge on 21 June

Gauges recording total canyon flow (channel plus conduits), no large reservoir upstream. Value: mean over years of the mean daily discharge for 21 June +-7 days (`hydro.json`).

| Gauge | Area (km^2) | Mean basin elevation (m) | Years | Q 21 June (m^3/s) | p10 to p90 of years | June mean |
|---|---|---|---|---|---|---|
| 10168500 Big Cottonwood near SLC (canyon mouth) | 129.5 | 2,606 | 59 (1931 to 1989) | 5.80 | 2.48 to 8.84 | 6.35 |
| 10167500 Little Cottonwood near SLC | 71.0 | 2,698 | 6 (1964 to 1980) | 8.66 | 6.22 to 10.70 | 8.42 |
| 10167450 Little Cottonwood at Tanner Flat | 39.6 | 2,860 | 4 (2004 to 2007) | 3.54 | 2.17 to 5.00 | 3.89 |
| 10170000 Mill Creek near SLC (mouth) | 56.2 | 2,346 | 6 (1964 to 1980) | 0.87 | 0.53 to 1.12 | 0.97 |
| 10169800 Mill Creek above Elbow Fork | 19.9 | 2,553 | 5 (1964 to 1968) | 0.59 | 0.40 to 0.74 | 0.68 |
| 10164500 American Fork above upper powerplant | 132.3 | 2,582 | 95 (1927 to 2026) | 4.94 | 1.58 to 9.61 | 5.25 |
| 10172500 City Creek | 49.7 | 2,105 | 6 | 0.98 | 0.42 to 1.37 | 1.14 |
| 10171500 Parleys (1910 to 1914, before Mountain Dell) | 129.8 | 2,110 | 5 | 1.16 | | 1.42 |
| 10172000 Emigration | 47.7 | 1,965 | 10 | 0.38 | 0.14 to 0.81 | 0.50 |
| 10172200 Red Butte | 18.8 | 2,076 | 11 | 0.16 | 0.10 to 0.20 | 0.18 |

Late June is the falling limb of the snowmelt peak: Big Cottonwood's 21 June flow is close to its June mean, and the year-to-year range is a factor of 3.6 (p10 to p90).

**Regional relation:** ln Q21 = -10.60 + 1.033 ln A + 2.844 H, with A in km^2 and H the mean basin elevation in km. Leave-one-out error: median 41% (Big Cottonwood +11%, Mill Creek +51%, Little Cottonwood -58%, Emigration -9%). Each 100 m of mean basin elevation raises late-June flow by 33%: high basins (Little Cottonwood, Alta) still melt in late June while low ones (Emigration, Red Butte) are near base flow. The scatter between Mill Creek and Little Cottonwood at similar elevation is real (snow loading, aspect, geology) and is the limit of a two-predictor model; a snowmelt-degree-day model on SNOTEL and PRISM is the step up (task water-rivers-0006).

Caveats, stated: most canyon gauges stopped by 1980 to 1990, so the climate is 1931 to 1989, not 1991 to 2020 (ADR 0004); Red Butte, the one near-natural gauge with recent data, had no complete 21 June windows in 1991 to 2020 in this download, so the shift is not measured yet. That 10168500 is total flow (channel plus municipal conduit) is inferred from the paired "(channel)" site 10168499, UNVERIFIED.

### 2.2 Hydraulic geometry

2,105 USGS channel measurements (width, area, velocity, discharge; Water Data OGC API `channel-measurements`) at 19 mountain sites (gauge elevation >= 1,450 m, area <= 300 km^2: Red Butte, Little and Big Cottonwood, Mill Creek, American Fork, East Canyon and its tributaries). Pooled fit, log w = a + b log Q + c log A:

| | a | b (log Q) | c (log A) | leave-one-site-out median error | residual sd (ln) |
|---|---|---|---|---|---|
| width w (m) | 0.610 | 0.170 | 0.256 | 20% | 0.24 |
| depth d (m) | -1.420 | 0.284 | 0.052 | 17% | 0.24 |
| velocity v (m/s) | 0.810 | 0.545 | -0.308 | 20% | 0.29 |

At a station (fixed A) width grows as Q^0.17, depth as Q^0.28, velocity as Q^0.55: the classic mountain-stream pattern where most of a flow increase goes into velocity (Leopold and Maddock 1953, USGS PP 252, give at-a-station b = 0.26, f = 0.40, m = 0.34 for mixed rivers). The engine takes w and d from the fit and v = Q / (w d) so continuity holds exactly.

The Jordan is outside that fit: its own 599 measurements (Narrows, 90th South, 1700 South, 5th North, Cudahy Lane) give w = 11.3 Q^0.16 and d = 0.37 Q^0.38. Those sections are the channelized river; the natural river was likely wider and shallower in places (UNVERIFIED; the meander task revisits it).

### 2.3 The Jordan's natural flow

Measured, depleted: Narrows (below the canal heads) 20.3 m^3/s on 21 June (1936 to 1990, 55 years), 1700 South 4.0 m^3/s (1943 to 2026; the Surplus Canal takes most of the river at 2100 South), Cudahy Lane 5.4 m^3/s. Utah Lake budgets: modern outflow about 930,000 acre-ft/yr total, of which 46% to the Jordan (BYU Utah Lake pages); 1941 to 1990 inflow net of agricultural use about 538,000 acre-ft/yr, with 308,000 to the Jordan and 230,000 to net evaporation (Utah water-rights report, see References). None is a pre-development budget. Natural June outflow must exceed the measured 20 m^3/s plus the June canal diversions at the Narrows. **Chosen for v1: 40 m^3/s from Utah Lake on 21 June (range 30 to 60, UNVERIFIED)**, plus the regional relation for the tributaries below the Narrows (canyon creeks add 15 to 20 m^3/s by 1700 South). The engine-visible consequence (width 20 to 21 m, depth 1.5 to 1.6 m, velocity 1.3 to 1.4 m/s) is only weakly sensitive (w ~ Q^0.16). A water-balance reconstruction is task water-rivers-0006.

### 2.4 Reach values (v1 product)

| Place | A (km^2) | Slope | Q 21 June (m^3/s) | Width (m) | Depth (m) | Velocity (m/s) | Froude | Unit stream power (W/m^2) | Bed class |
|---|---|---|---|---|---|---|---|---|---|
| Big Cottonwood at the mouth | 130 | 0.049 | 6.2 | 8.7 | 0.52 | 1.36 | 0.60 | 340 | step-pool |
| Big Cottonwood at Silver Fork | 22 | 0.067 | 1.7 | 4.4 | 0.33 | 1.18 | 0.65 | 254 | step-pool |
| Little Cottonwood at the mouth | 71 | 0.048 | 4.3 | 7.0 | 0.46 | 1.35 | 0.64 | 292 | step-pool |
| Mill Creek at the mouth | 56 | 0.044 | 1.3 | 5.4 | 0.32 | 0.74 | 0.42 | 100 | step-pool |
| Bells Canyon at the mouth | 10.5 | 0.21 | 0.63 | 3.1 | 0.24 | 0.85 | 0.55 | 412 | cascade |
| Red Butte at the gauge | 19 | 0.049 | 0.19 | 2.9 | 0.17 | 0.37 | 0.28 | 31 | step-pool |
| Jordan at the Narrows | 7,343 | 0.014 | 40 | 20.4 | 1.53 | 1.28 | 0.33 | 261 | pool-riffle |
| Jordan at 1700 South | 8,560 | 0.0024 | 48 | 21.1 | 1.64 | 1.40 | 0.35 | 53 | pool-riffle |

Bed classes by slope after Montgomery and Buffington (1997, GSA Bulletin 109): cascade above 0.08, step-pool 0.03 to 0.08, plane-bed 0.015 to 0.03, pool-riffle 0.001 to 0.015, dune-ripple below 0.001. Wet network: step-pool 517 km, pool-riffle 449, cascade 391, plane-bed 283, dune-ripple 82. Froude numbers of 0.3 to 0.65 agree with Grant's (1997, WRR 33) observation that steep mobile-bed channels self-limit near critical flow: locally (over steps and boulders) the flow goes supercritical and makes standing waves and hydraulic jumps, while reach means stay subcritical.

## 3. What flowing water looks like at every distance

### 3.1 How big it is on screen

| Feature | Size | 1 px at | 8 px at |
|---|---|---|---|
| Riparian corridor (Jordan cottonwoods; ecology: Mill Creek strip 60 to 120 m) | 60 to 500 m | 56 to 470 km | 7 to 58 km |
| Jordan River | 20 m | 19 km | 2.3 km |
| Big Cottonwood at the mouth | 8.7 m | 8.1 km | 1.0 km |
| Mill Creek | 5.4 m | 5.0 km | 630 m |
| Bells Canyon creek | 3.1 m | 2.9 km | 360 m |
| Step spacing (1 to 4 widths, Montgomery and Buffington 1997) on Big Cottonwood | 9 to 35 m | 8 to 33 km | 1 to 4 km |
| Pool-riffle spacing (5 to 7 widths, Leopold, Wolman and Miller 1964) on the Jordan | 100 to 150 m | | 12 to 18 km |
| Stationary surface wave at U = 1.36 m/s (section 3.3) | 1.2 m | 1.1 km | 140 m |
| Capillary ripple (minimum phase speed) | 1.7 cm | 16 m | 2 m |

### 3.2 By band

- **B0 (orbit) and the B1 descent:** no stream is resolved. Rivers appear only through the **riparian corridor** (ecology's community field) and, when sun and camera line up, a **specular glint line**: a 20 m Jordan seen from 20 km covers 1 px; with a calm-ish surface its glint is as bright as the sky reflection of a lake. The Great Salt Lake's delta plumes (water-lakes) are the Jordan's visible signature from orbit.
- **B2 (10 to 1 km):** the Jordan is 2 to 20 px wide; canyon creeks go from sub-pixel to a few pixels. What reads is reflectance: the sky reflected at grazing angles (Fresnel rises from 2% at nadir toward 100% at grazing), a dark line where the water reflects dark canyon walls, white where riffles and cascades whiten the surface. Water is a mixture fraction of the pixel; it must be rendered with sub-pixel coverage (width / footprint), never a hard 1 px line that crawls.
- **B3 (1 km to 100 m):** a ribbon of water with banks. Surface texture becomes visible as **bed-locked patterns** (standing waves over steps and boulders, foam lines below drops), glints, reflections of the canyon walls and trees in pools, and the colour of the bed through shallow water.
- **B4 (100 m to 1 m):** riffles and ripples resolved, foam patches drifting at surface speed, the bed visible through 0.2 to 0.5 m of clear water with refraction and caustics, wet rock at the edges, splashes at cascades.

### 3.3 The physics that makes a creek look like a creek

1. **Most of the pattern does not move.** In a stream, the waves you see over rocks and steps are standing waves: their phase speed against the current equals the current speed, so they are fixed to the bed. In deep water a gravity wave is stationary when its phase speed g / k = U^2, so wavelength lambda = 2 pi U^2 / g: 0.16 m at 0.5 m/s, 0.64 m at 1 m/s, 1.2 m at 1.36 m/s (Big Cottonwood), 2.6 m at 2 m/s. In shallow water the wave speed is sqrt(g d) and stationary waves sit where Fr approaches 1. **Below 0.23 m/s (the minimum phase speed of capillary-gravity waves, at 1.7 cm wavelength) no stationary wave can exist, so slow pools are glassy and mirror the banks.** This gives a sharp, physical rule: smooth where v < 0.23 m/s, standing-wave texture with wavelength 2 pi v^2 / g and amplitude growing with Froude number where faster.
2. **What does move is advected:** foam, bubbles, floating debris and the small turbulent boils travel at the surface velocity (about 1.1 to 1.2 times the mean velocity at the centre of a channel; UNVERIFIED factor, standard open-channel profile), slowing toward the banks.
3. **Whitewater** forms where unit stream power and Froude number are high: Bells Canyon (412 W/m^2, cascade) is white; Mill Creek at the mouth (100 W/m^2, Fr 0.42) is mostly clear with riffles. Stream power is the driver for foam coverage, calibrated against photos (M3 metric).
4. **Clarity:** Wasatch granite and quartzite canyons carry little fine sediment; at the late-June snowmelt the water is cold (UNVERIFIED, about 5 to 8 C) and mostly clear, with some suspended sediment on the falling limb (turbidity in NTU from the Water Quality Portal: task water-rivers-0006). With 0.2 to 0.5 m depth the bed is visible everywhere a reflection does not hide it; the Jordan (1.5 m, fine sediment, algae) is green-brown and opaque at about 0.5 to 1 m (UNVERIFIED Secchi depth).
5. **Reflection vs transmission:** looking down into a creek from a bank (incidence under 50 degrees) 2 to 4% is reflected and the bed dominates; from the B2-B3 descent at grazing angles over 75 degrees the sky and canyon reflection dominates (Fresnel).

## 4. How to render it best and cheapest

### 4.1 What engines and papers do

| Technique | Source | What it gives | Cost (estimate at 1080p, rivers 10% of screen unless said) |
|---|---|---|---|
| Flow maps, two phases half a period apart, cross-faded to hide the reset | Vlachos, "Water Flow in Portal 2", SIGGRAPH 2010 Advances in Real-Time Rendering; the flow shader goes back to Naughty Dog's Uncharted 1 (Gonzalez-Ochoa) | advected normals and foam with arbitrary velocity fields | 2 fetches per layer per phase: 4 to 8 fetches; about 0.02 to 0.05 ms |
| Flow maps plus wave particles stacked for rapids | Gonzalez-Ochoa, "Rendering Rapids in Uncharted 4", SIGGRAPH 2016 Advances; wave particles: Yuksel, House and Keyser, SIGGRAPH 2007 | interactive rapids with displacement | particle splat pass plus flow maps: about 0.2 to 0.5 ms (UNVERIFIED) |
| Procedural velocity field from the channel's banks, adaptive wave sprites | Yu, Neyret, Bruneton and Holzschuch, "Scalable real-time animation of rivers", Eurographics 2009 (CGF 28(2)) | whole river networks from a centreline and banks, no simulation | screen-adaptive; designed for exactly our case |
| Lagrangian texture advection | Yu et al. 2011, IEEE TVCG 17; Neyret 2003 "Advected textures", SCA | advection without the flow-map pulsing, spectrum preserved | more than flow maps; worth it only for B4 close-ups |
| GPU shallow-water simulation | Chentanez and Muller-Fischer, "Real-time Eulerian water simulation using a restricted tall cell grid", SIGGRAPH 2011; NVIDIA "Raging Rapids Ride" demos | real hydraulics, jumps, splashes | 0.2 to 1 ms for a 256^2 to 512^2 patch (UNVERIFIED); only for a hero patch |
| Water surface wavelets, wave packets | Jeschke and Wojtan 2017 (TOG 36(4)); Jeschke et al. 2018 (TOG 37(4)) | interaction waves around obstacles | research-grade, later |
| Screen-space reflections, stochastic | Stachowiak, "Stochastic Screen-Space Reflections", SIGGRAPH 2015 | glossy reflections of on-screen content | 0.3 to 0.6 ms full screen at half resolution (UNVERIFIED for our GPU); belongs to `lighting-gi` |
| Normal-variance prefiltering | Toksvig 2005 (JGT); Olano and Baker, LEAN mapping, I3D 2010; ocean Decision 4 (Bruneton et al. 2010) | no shimmer, correct glint at distance | 1 to 2 ALU ops; required by ADR 0010 |

### 4.2 Chosen approach (M2), by cost and by physics

1. **Geometry:** a ribbon per reach (centreline plus half-width each side, about 1 vertex pair per 2 m at B4, per 16 m at B3), heights from the monotone-smoothed thalweg profile of the terrain at the centreline, drawn into the shared visibility buffer as a water material id. Below 1 px width (B1-B2) no ribbon: a coverage line (analytic distance to the centreline in the terrain/water material pass, coverage = clamp(width / footprint)).
2. **Velocity field, procedural, no simulation:** u(s, n) = U(s) t(s) phi(n), with U the reach mean velocity, t the tangent, phi a cross-channel profile with mean 1 (1.5 (1 - (2n/w)^2), parabolic), shifted to the outer bank in bends (curvature from the centreline). Pure function of position, deterministic (Yu et al. 2009 idea, simplified).
3. **Surface normals:** two terms, both procedural (rule 1 forbids authored normal maps; the noise tiles are generated by code at startup):
   - **Bed-locked standing waves** in world space, not advected: wavelength 2 pi v^2 / g oriented across the flow, amplitude a function of Froude number and the bed class (steps and boulders from `terrain-micro` later), zero below v = 0.23 m/s. Costs one noise evaluation; nothing to advect, no pulsing.
   - **Advected turbulence and foam** by a two-phase flow map along the procedural velocity, phase period chosen so the per-phase advection distance stays under half the noise feature size (Vlachos 2010), time from integer `SimTime` modulo 2,048 s (ocean's rebase), so the field is a pure function of (position, time).
4. **Foam coverage** from unit stream power and Froude number per reach (calibrated later against photos), modulated by the standing-wave crests; footprint-prefiltered to its mean so a white cascade stays the same grey-white from 5 km (ADR 0010 rule 1).
5. **Shading:** the shared `water_surface` module (ocean Decision 2): Fresnel, sky reflection, glint with slope variance = resolved standing-wave and turbulence variance + unresolved remainder (river slope budget, the analogue of ocean Decision 4 with Froude instead of wind driving the total), upwelling from an IOP set per body (clear mountain stream, Jordan), bed through the water from `vis.depth_solid` with the Lee et al. 1999 shallow-water term.
6. **Reflections:** `lighting-gi`'s proposed `reflect_radiance` (water-lakes Open question 3); rough streams mostly need the sky, pools need the canyon walls.
7. **Prefiltering:** coverage line at B1-B2; normal variance into roughness at every band (Toksvig); foam mean preserved; standing-wave amplitude fades as its wavelength drops under 2 px, its slope variance moving into the BRDF.

Bottom-up cost at the worst Dive point (B4 beside Big Cottonwood, water 30% of the screen, 0.6 M pixels): about 12 texture fetches (2 noise tiles x 2 phases x 2 layers, foam, flow params, sky view, depth) and about 300 ALU ops per pixel: 7 M fetches and 0.2 GFLOP, under 0.1 ms on a 4070-class GPU; the pass cost is dominated by the colour and depth traffic of the shared water pass, which is counted in `pass.water`. Estimate: rivers <= 0.15 ms of the 0.4 ms `pass.water` and <= 0.05 ms of geometry. To be measured (water-rivers-0005).

### 4.3 Rejected or deferred, and why

- **Shallow-water simulation for the network:** 1,722 km of wet channel cannot be simulated; a hero-patch simulation at B4 is a later option (water-rivers-0008 list, not M2).
- **Authored flow maps and normal maps:** forbidden (rule 1); the procedural velocity and generated noise tiles replace them.
- **Carving the terrain under every creek:** lidar already contains the trough; carving changes `terrain`'s heights (and its lidar RMSE metric) for little visual gain. Instead suppress positive refinement under water (ADR 0033).

## 5. Should `water-flow` stay a separate layer?

**No, fold it into `water-rivers`.** The flow animation is a function of the river's own hydraulics (velocity, depth, Froude, stream power, bed class); splitting it creates a contract that carries every attribute across and two owners for one shader. Lakes and the ocean animate by wind and own their waves already. What `water-flow` could still mean later (genuine fluid simulation: water around a hand or a rock at B4-B5, waterfalls, splashes) is a `water-rivers` B4 task or `micro-water` (B5-B6). Proposal for LAYERS.md: mark `water-flow` "merged into `water-rivers`" (lead decision).

## 6. Open questions

1. The Jordan's natural June flow (40 m^3/s, range 30 to 60, UNVERIFIED): needs a Utah Lake water balance without depletions.
2. Climate shift from the 1931 to 1989 gauge years to 1991 to 2020: not measured.
3. Natural valley-floor courses of the piped creeks: GLO plats.
4. 3DHP for HU 1602: when complete, compare against our D8 and the lidar thalweg.
5. Surface-velocity factor and cross-channel profile for steep step-pool channels: literature check (Wohl, "Mountain Rivers Revisited", 2010) pending.
6. Water clarity and colour per stream in late June: WQP turbidity, Landsat over the Jordan.

## References

- Barnes, Lehman and Mulla 2014, "Priority-flood: an optimal depression-filling and watershed-labeling algorithm for digital elevation models", Computers and Geosciences 62, 117-127.
- O'Callaghan and Mark 1984, "The extraction of drainage networks from digital elevation data", CVGIP 28.
- Montgomery and Dietrich 1988, "Where do channels begin?", Nature 336, 232-234.
- Montgomery and Buffington 1997, "Channel-reach morphology in mountain drainage basins", GSA Bulletin 109(5), 596-611.
- Grant 1997, "Critical flow constrains flow hydraulics in mobile-bed streams: a new hypothesis", Water Resources Research 33(2), 349-358.
- Leopold and Maddock 1953, "The hydraulic geometry of stream channels and some physiographic implications", USGS Professional Paper 252.
- Leopold and Wolman 1960, "River meanders", GSA Bulletin 71, 769-794. Leopold, Wolman and Miller 1964, "Fluvial Processes in Geomorphology".
- Vlachos 2010, "Water Flow in Portal 2", SIGGRAPH Advances in Real-Time Rendering. Gonzalez-Ochoa 2016, "Rendering Rapids in Uncharted 4", SIGGRAPH Advances. Naughty Dog, "Water Technology of Uncharted", GDC 2012: https://www.slideshare.net/slideshow/water-technologyofunchartedgdc2012/12977478
- Yuksel, House and Keyser 2007, "Wave Particles", ACM TOG 26(3).
- Yu, Neyret, Bruneton and Holzschuch 2009, "Scalable real-time animation of rivers", Computer Graphics Forum 28(2). Yu et al. 2011, "Lagrangian texture advection", IEEE TVCG 17. Neyret 2003, "Advected textures", SCA.
- Chentanez and Muller-Fischer 2011, "Real-time Eulerian water simulation using a restricted tall cell grid", ACM TOG 30(4).
- Jeschke and Wojtan 2017, "Water wave packets", ACM TOG 36(4). Jeschke et al. 2018, "Water surface wavelets", ACM TOG 37(4).
- Stachowiak 2015, "Stochastic Screen-Space Reflections", SIGGRAPH Advances. Toksvig 2005, "Mipmapping normal maps", JGT 10(3). Olano and Baker 2010, LEAN mapping, I3D. Bruneton, Neyret and Holzschuch 2010, Eurographics (ocean Decision 4).
- Lee, Carder, Mobley, Steward and Patch 1999, Applied Optics 38 (shallow-water reflectance).
- USGS NHDPlus High Resolution map service: https://hydro.nationalmap.gov/arcgis/rest/services/NHDPlus_HR/MapServer ; 3DHP: https://www.usgs.gov/3dhp ; 3DEP 1/3" COGs: https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/
- USGS NWIS daily values: https://waterservices.usgs.gov/nwis/dv/ ; USGS Water Data OGC API channel measurements: https://api.waterdata.usgs.gov/ogcapi/v1/collections/channel-measurements
- Utah Lake budget: BYU, "About Utah Lake": https://pws.byu.edu/utah-lake/about-utah-lake ; Utah water rights report: https://waterrights.utah.gov/docSys/v920/w920/w920008w.pdf ; USGS OFR 84-455: https://pubs.usgs.gov/of/1984/0455/report.pdf
- Jordan River history: Jordan River Corridor Preservation Study (Saratoga Springs): https://saratogasprings-ut.gov/DocumentCenter/View/141/Jordan-River-Corridor-Preservation-Study ; Utah History Encyclopedia: https://www.uen.org/utah_history_encyclopedia/j/JORDAN_RIVER.shtml ; University of Utah collections: https://collections.lib.utah.edu/details?id=1140639 ; "Three Decades of Channel Change on the Jordan River", USU 2012: https://digitalcommons.usu.edu/runoff/2012/Posters/1
