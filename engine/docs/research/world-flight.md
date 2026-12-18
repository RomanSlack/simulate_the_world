# World flight from the desktop launcher

2026-12-14 · terrain-0046 · [Proposed ADR 0080](../decisions/0080-world-flight.md) · [Mountain gallery](../../gallery/2026-12-14/natural-ranges/index.md) · [Earlier flights](../../gallery/2026-12-14/world-flight/index.md)

## Try it

Open Simulate the World. Click Earth, choose **Alps** or **Saved views → Himalaya west**, then **Fly**. The small arrow beside Fly selects **Plane** or **Creative**. For an exact location, click the coordinates, type signed latitude and longitude such as `35.396, 138.716`, then press Enter. The 1920 × 1080 window is the largest display option.

Plane cruises automatically. A/D bank, W/S climb and dive, and Space recentres the view. Creative hovers when you release the keys. WASD moves horizontally, Space climbs, Shift descends and Ctrl boosts. The wheel changes speed. I opens the guide, M toggles Creative, X toggles Plane, Z goes above the cloud deck and Esc releases the mouse.

The natural lens uses a 51° vertical field of view. Plane starts at a pitch of -10°. Creative uses the saved pitch. Eye height is relative to the measured ground under the start, not sea level.

| View | Coordinates | Heading | Eye above ground |
| --- | --- | ---: | ---: |
| Himalaya west | 27.978, 86.853 | 289° | 3,250 m |
| Khumbu Himal | 27.977, 86.853 | 80° | 3,250 m |
| Alps | 46.58, 8.01 | 70° | 1,850 m |
| Yosemite Valley | 37.746, -119.656 | 98° | 1,450 m |
| Mount Fuji | 35.396, 138.716 | 156° | 2,250 m |
| Other locations | User selection | 156° | 2,250 m |

This is a contemporary **Fly** experiment for launch points outside 39 to 42° N, 113 to 110° W. The existing Utah scene selection and Walk path stay in place. The solar clock changes the engine lighting. Both Himalayan views use the October 1, 2026 22 UTC snapshot when installed because the May cloud deck obscures the ridges there. Other views default to May 10, 2012 21 UTC. The solar date stays in May 2012. Set `STW_FLIGHT_SKY` to override weather. The imagery reflects other dates. Neither the weather nor the scene represents a live observation.

## Why a 1080p frame can look soft

At 2,250 m above ground and 51° vertical field of view, a pixel looking straight down spans about 2 m. A single 10 m colour sample covers five such pixels. Atmospheric extinction, texture filtering and coarser geometry further soften the horizon. A sharper mesh cannot recover a summit that the source itself missed.

| Data | Original world outside Utah | Local flight |
| --- | --- | --- |
| Relief | ETOPO L11, about 4.5 km cells | GLO-30 to L19, about 17 m cells near launch. USGS 3DEP to L20 where available. Full GLO-90 to L17, about 70 m cells at middle distances. |
| Colour | June MODIS A10, about 9 km cells | WorldCover Sentinel-2 2021 annual composite to A18 regionally and A20 near the start, about 10 m. |
| Fine contrast | None from orthophotos | A 6 km square southeast of launch, 3,072 samples across, about 2 m. USGS NAIP or © swisstopo where available. |

These are nominal sample spacings. Coverage varies by latitude, actual source availability and render level. The windows extend about 7.8 km each side for fine Sentinel colour, 31 km for the regional view and 89 km for distant elevation north and south. Each fades before its edge. The orthophoto inset is centred roughly 3.6 km along bearing 156°, independent of the saved view, so turning around can expose softer ground straight away. A long flight runs out of local detail. Relaunch at a new point to prepare another area.

The page maker reads only intersecting GeoTIFF windows. It samples the cube grids with shared borders, adds the EGM2008 geoid offset to the DSM, and encodes the current page formats. The launcher supplies these directories through `STW_TERRAIN_PAGES` and `STW_ALBEDO_DIR`. A 404 on GLO-30 tries GLO-90. Outages during raster reads leave the previous global world usable. A missing orthophoto leaves the satellite layer usable. Above 89.5° latitude the preset uses the global map. Check the session log in `$XDG_STATE_HOME/stw` or `~/.local/state/stw` for the coverage line.

## Reproduce

Start with the existing desktop player, global terrain v4 (v4n on the pod), albedo/v5-june, the EGM2008 PROJ grid and the era5-2012-05-10T21 cloud snapshot. For US relief, install `us_noaa_g2018u0.tif` under `$STW_DATA/proj`. Without the optional NAVD88 grid, the launcher keeps Copernicus heights. The new Python environment is separate from GTK. Without it Fly uses the existing global pages. The launcher looks up the page maker and the play script relative to its own installation.

```sh
export STW_DATA=${STW_DATA:-/data/stw}
export CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=4 OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 MKL_NUM_THREADS=4
venv="$STW_DATA/derived/flight/venv"
nice -n 19 python3 -m venv "$venv"
nice -n 19 "$venv/bin/python" -m pip install numpy scipy pyproj rasterio requests pillow
nice -n 19 "$venv/bin/python" layers/terrain/tools/test_flight.py
nice -n 19 "$venv/bin/python" layers/terrain/tools/flight.py 46.58 8.01
nice -n 19 tools/wasatch-launcher
```

Initial preparation needs internet access. The desktop now has seven v10 page sets (1.5 GiB) and 809 MiB of reusable source windows. With source windows already available, the desktop built Khumbu in 5.44 s, Alps in 11.18 s, Yosemite in 9.71 s and Fuji in 7.69 s. The two Himalayan views share one page set. All three installed-app checks reused cached pages in under 0.01 s. Player startup is separate. Cold shaders can take another minute.

New builds require 700 MB free. With the app closed, remove only the desired coordinate directory in `$STW_DATA/derived/flight/v10` to regenerate it, for example after installing the vertical grid. Keep the venv, windows and ortho directories. Previous versions are unused by v10.

## How much mountain detail survived

Heights stay in metres with no vertical exaggeration. Pass 7 uses cubic interpolation on the near Copernicus grid. In the contiguous US it feathers in 1/3 arcsecond 3DEP bare earth after converting NAVD88 to ellipsoidal height. Pass 10 reads 1,200 distant samples per degree instead of 600 and extends L17 through the outer patch. The extra page density reduces resampling loss. Source spacing remains about 30 m, 10 m and 90 m respectively.

| Comparison with source posts | Samples | Earlier p95 error (m) | New p95 error (m) |
| --- | ---: | ---: | ---: |
| Alps, GLO-30 | 185,761 | 3.729 | 0.773 |
| Mount Fuji, GLO-30 | 185,761 | 2.091 | 0.461 |
| South Khumbu, GLO-30 | 185,761 | 5.087 | 1.148 |
| Yosemite, 3DEP | 178,822 | 31.493 | 0.766 |
| Distant Alps, GLO-90 | 22,207 | 46.651 | 8.149 |
| Distant Fuji, GLO-90 | 15,087 | 47.243 | 10.463 |

These are absolute differences between decoded pages and the input, **not survey errors**. At the source coordinates, bilinearly sample the encoded height page with its two-cell border, decode the page offset and scale and subtract the matching geoid correction. Near tests compare v6 L18 with v7 L19 or L20 within ±0.0599° of the rounded start for Copernicus. South Khumbu used 27.921, 86.895. Yosemite samples every third 3DEP post inside the inset. Switching from a surface model to bare earth increased Yosemite p95 against the old surface from 3.449 to 30.746 m. The difference includes vegetation. Distant tests compare v6 L16 with v10 L17 on every eighth positive GLO-90 post along both axes, between 40% and 65% of the rectangular half-span, before the outer fade. Render LOD can be coarser.

For example, GLO-30 tops out at 8,737.79 m within ±0.005° of 27.9881, 86.925. The [surveyed summit](https://giwmscdntwo.gov.np/media/pdf_upload/sd%20journal%202078_yvrpebb.pdf#page=73) is 8,848.86 m. The roughly 111 m difference remains in the source. Preserve surrounding ridges and seek a better measured DEM before adjusting any peak.

## Snow, rock and canopy

The annual WorldCover composite lacked 68.4% of colour samples between 6,000 and 7,000 m in the south Khumbu test window and 44.1% between 3,000 and 4,000 m in the Alps window. Pass 8 estimates missing land from local 200 m elevation bands, darkening steep convex faces. Strong near-infrared response controls the vegetation tint. Pass 9 uses green and shortwave infrared from fixed Sentinel-2 scenes for missing near pixels in Khumbu (November 7, 2024) and the Swiss Alps (November 16, 2024). The ratio estimates the snow fraction and the green return supplies local contrast. Existing valid samples survive. This is a visual reconstruction across dates. Acquisition shadows remain, and a large gap elsewhere may still look smooth.

## Evidence and rejected experiments

Flight runs used the same apps/stw desktop player binary on a headless L40S, 1920 × 1080, a scripted eight-second turn, an exclusive GPU lock and 100 ms clock sampling. Table values omit the first 100 frames from each series. The early cloud tests share the same scene within the sweep. The last row also changes source data.

| Alps run | Mean FPS | Wall p99 ms | GPU p99 ms |
| --- | ---: | ---: | ---: |
| Full cloud march | 91.24 | 12.005 | 6.776 |
| 72 far steps, 4 sun samples | 106.26 | 11.003 | 5.957 |
| 56 far steps, 3 sun samples | 107.76 | 11.002 | 5.454 |
| 56 repeat | 106.66 | 11.003 | 5.455 |
| Pass 6, aerial contrast through A20 | 105.27 | 11.002 | 5.417 |

The last 70 clock samples on that final Alps run were P0 at 2,520 MHz. Including startup frames the summary reported 105.60 FPS, wall p99 11.002 ms and GPU p99 10.642 ms. Peaks after warmup were 16 missing requests and one stale request. No overflow, cap or guard violation. The Bay run averaged 122.72 FPS including startup but clocks varied, so exclude it from timing comparisons. Both seven-second recordings contain 210 frames at 30 FPS with zero capture drops.

Quarter-rate distant cloud updates left stripes in motion. Reject even though the counter showed 122.23 FPS. An Overture height experiment put roofs into a terrain grid. Towers came out pointed even at finer tessellation. All shipped presets exclude that experiment. In the Alps, empty pixels in the annual composite clustered above 3,000 m. Filling missing land colour from nearby 200 m elevation bands helps preserve snow, but cannot restore the original scene.

Both terrain quick runs repeated the pose, leaves and draw lists on all three paths. Both invalidated timing with clock_never_warm and clock_not_ok. The CPU load warning also excludes CPU scores. The RTX 4070 SUPER desktop was in use. Its shared-lock playback checks only verify startup, location, mode and shutdown. The 10 ms p99 Dive gate remains open.

## 1080p range flights, pass 10

The same headless L40S procedure used the saved poses above. The camera and weather differ from the early sweep. Do not interpret the difference as a speedup.

| Flight | Full mean FPS | Full wall p99 ms | Full GPU p99 ms | Warm mean FPS | Warm wall p99 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Khumbu Himal | 125.81 | 9.987 | 4.291 | 125.47 | 9.018 |
| Alps | 106.65 | 11.002 | 5.854 | 107.32 | 11.002 |

Both kept P0 at 2,520 MHz for the final 70 samples. Warm counts peaked at 24 missing and 4 stale requests in Khumbu, 17 and 1 in the Alps, with zero overflow, cap or guard violations. Exclude Yosemite timing because clocks varied. Each of four separate live recordings has 270 frames at 30 FPS, zero capture drops. The west recording starts 0.001° south of the saved west view. The release build and 18 terrain tests passed, one ignored. The new quick run confirmed all three determinism checks and again invalidated timings for clock and CPU conditions. No reference gate claim.

On the desktop RTX 4070 SUPER, the installed GTK launcher reached the first 1920 × 1080 frame and stopped cleanly in Khumbu Plane, Himalaya west Plane and Yosemite Creative. UI checks covered 360, 390, 430, 768, 1024, 1280 and 1920 px.

## What to build next

1. Stream by predicted camera position and screen error. Keep a drawable parent until the new terrain, colour and shadow pages are resident. Test a 100 km traverse, rapid turns and an offline transition. Measure visible gaps, frame p99 and bytes per km. [Cesium Native](https://cesium.com/learn/cesium-native/ref-doc/selection-algorithm-details.html) describes tile selection and ancestor fallback. [Vitrine](https://github.com/felixpy/vitrine/tree/main/src/scenes/three-cirrus-flight/world) separates scheduling and terrain atlas blending. The [Flight Simulator FAQ](https://flightsimulator.zendesk.com/hc/en-us/articles/12702272798364-Microsoft-Flight-Simulator-2024-FAQ) describes streaming world data.
2. Compare higher-resolution measured mountain DEMs using common vertical grids. Check peaks, saddles and valley widths on fixed transects. Measure silhouette error at altitude and during a bank.
3. Separate acquisition shadows from albedo before adding more contrast. Measured detail must remain stable through texture transitions. [Wicked Engine](https://github.com/turanszkij/WickedEngine/blob/master/WickedEngine/wiTerrain.cpp) uses terrain chunks and sparse textures. [Alpine Lake](https://github.com/Leonxlnx/procedural-alpine-lake) illustrates the detail possible with a limited terrain footprint. The saved OpenEarthVR GlobeView loads photogrammetry with pre-existing lighting. That approach complicates changing the sun.

## Data credits

- [USGS 3DEP](https://www.usgs.gov/3d-elevation-program/about-3dep-products-services), 1/3 arcsecond elevation, and NOAA GEOID18 for the US height conversion.
- Contains modified Copernicus Sentinel data (2024), [Sentinel-2 L2A](https://registry.opendata.aws/sentinel-2-l2a-cogs/) via Element 84. Scene identifiers are pinned in `layers/terrain/tools/alpine.py`.

- [Copernicus DEM](https://registry.opendata.aws/copernicus-dem/), accessed 2026-12-14. Produced using Copernicus WorldDEM-30 and WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA. All rights reserved.
- [ESA WorldCover](https://esa-worldcover.org/en/data-access), CC BY 4.0. © ESA WorldCover project 2021. Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium. Reprojected, filtered and gap-filled for display.
- [USGS National Map](https://www.usgs.gov/faqs/what-sources-were-used-imagery-national-map-services), USDA NAIP imagery. Swiss imagery © [swisstopo](https://www.swisstopo.admin.ch/en/terms-of-use-free-geodata-and-geoservices). Only local luminance contrast is transferred.
- Rejected building trials only. [Overture Maps Foundation](https://docs.overturemaps.org/attribution/), release 2026-11-18.0, including © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), ODbL. No building data in the launcher or repository.

## Other launch checks

The same 1080p profile prepared Cape Town in 30.24 s and the Sahara in 31.60 s on the pod with some regional inputs cached. Mount Fuji took 70.42 s from a new location. Cape Town gains a clearer street pattern than pass 1 but still has flat roofs. The desert shows a distinct transition to softer detail in the distance. Fuji has strong colour variation in the snow. Compare further dates before attributing this to the material or to the optical composite.
