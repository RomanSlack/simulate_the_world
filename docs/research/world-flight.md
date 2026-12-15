# World flight from the desktop launcher

2026-12-14 · terrain-0046 · [Proposed ADR 0080](../decisions/0080-world-flight.md) · [Gallery](../../gallery/2026-12-14/world-flight/index.md)

## Try it

Open Simulate the World. Click Earth, choose **Alps** or **Saved views → San Francisco Bay**, then **Fly**. The small arrow beside Fly selects **Plane** or **Creative**. For an exact location, click the coordinates, type signed latitude and longitude such as `35.396, 138.716`, then press Enter. The 1920 × 1080 window is the largest display option.

Plane cruises automatically. A/D bank, W/S climb and dive, and Space recentres the view. Creative hovers when you release the keys. WASD moves horizontally, Space climbs, Shift descends and Ctrl boosts. The wheel changes speed. I opens the guide, M toggles Creative, X toggles Plane, Z goes above the cloud deck and Esc releases the mouse.

This is a contemporary **Fly** experiment for launch points outside 39 to 42° N, 113 to 110° W. The existing Utah scene selection and Walk path stay in place. The solar clock changes the engine lighting. Weather starts from the existing May 2012 snapshot and can be overridden. The imagery reflects other dates. Neither the weather nor the scene represents a live observation.

## Why a 1080p frame can look soft

At 2,250 m above ground and 56° vertical field of view, a pixel looking straight down spans about 2.2 m. A 10 m colour sample can cover 4.5 such pixels. The height model also contains roofs and trees averaged with the surface. Looking across a street exposes these rounded shapes. At the horizon, coarser geometry, atmospheric extinction and filtering all reduce contrast. More output pixels alone cannot produce vertical façades.

| Data | Original world outside Utah | Local flight |
| --- | --- | --- |
| Relief | ETOPO L11, about 4.5 km cells | GLO-30 to L18, about 35 m cells. GLO-90 overviews to L16, about 140 m cells at middle distances. |
| Colour | June MODIS A10, about 9 km cells | WorldCover Sentinel-2 2021 annual composite to A18 regionally and A20 near the start, about 10 m. |
| Fine contrast | None from orthophotos | A 6 km square ahead of the initial heading, 3,072 samples across, about 2 m. USGS NAIP or © swisstopo where available. |

These are nominal sample spacings. Coverage varies by latitude, actual source availability and render level. The windows extend about 7.8 km each side for fine Sentinel colour, 31 km for the regional view and 89 km for distant elevation north and south. Each fades before its edge. The orthophoto inset is centred roughly 3.6 km ahead, so turning around can expose softer ground straight away. A long flight runs out of local detail. Relaunch at a new point to prepare another area.

The page maker reads only intersecting GeoTIFF windows. It samples the cube grids with shared borders, adds the EGM2008 geoid offset to the DSM, and encodes the current page formats. The launcher supplies these directories through `STW_TERRAIN_PAGES` and `STW_ALBEDO_DIR`. A 404 on GLO-30 tries GLO-90. Outages during raster reads leave the previous global world usable. A missing orthophoto leaves the satellite layer usable. Above 89.5° latitude the preset uses the global map. Check the session log in `$XDG_STATE_HOME/stw` or `~/.local/state/stw` for the coverage line.

## Reproduce

Start with the existing desktop player, global terrain v4 (v4n on the pod), albedo/v5-june, the EGM2008 PROJ grid and the era5-2012-05-10T21 cloud snapshot. The new Python environment is separate from GTK. Without it Fly uses the existing global pages. The launcher looks up the page maker and the play script relative to its own installation.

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

Initial preparation needs internet access. A first desktop Bay visit took 55.45 s on pass 5. Pass 6 overlaps the aerial request with the raster reads. With the source windows cached, rebuilding the pages took 10.18 s for the Bay and 9.91 s for the Alps on the desktop. Already built pages skipped generation. These times exclude player startup, which can take another minute with cold shaders.

Pass 6 keeps the prepared Bay and Alps pages in `$STW_DATA/derived/flight/v6`, 294 and 298 MiB respectively. With Cape Town, Sahara and Mount Fuji also prepared, the five page sets occupy 963 MiB plus 389 MiB of source windows. The cache grows per destination. New builds require 700 MB free. With the app closed, the coordinate directories in v6 are disposable. Remove the relevant one to retry after a missing aerial layer. The raw windows and ortho directories are reusable. Keep the venv.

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

## What to build next

1. Stream by predicted camera position and screen error. Keep a drawable parent until the new terrain, colour and shadow pages are resident. Test a 100 km traverse, rapid turns and an offline transition. Measure visible gaps, frame p99 and bytes per km. [Cesium Native](https://cesium.com/learn/cesium-native/ref-doc/selection-algorithm-details.html) describes tile selection and ancestor fallback. [Vitrine](https://github.com/felixpy/vitrine/tree/main/src/scenes/three-cirrus-flight/world) separates scheduling and terrain atlas blending. The [Flight Simulator FAQ](https://flightsimulator.zendesk.com/hc/en-us/articles/12702272798364-Microsoft-Flight-Simulator-2024-FAQ) describes streaming world data.
2. Give buildings separate footprints, walls, roofs and shadow casters. Use a ground estimate below the DSM so heights are never added twice. Start with the Bay. In one [Overture evaluation tile](https://docs.overturemaps.org/examples/overture-tiles/) at z14/2621/6331, 2,610 of 2,837 buildings had heights. Check against silhouettes viewed from both sides, then test shadows at three solar angles. Use the release data and review attribution before distribution.
3. Separate acquisition shadows from albedo before adding more contrast. Measured detail must remain stable through texture transitions. [Wicked Engine](https://github.com/turanszkij/WickedEngine/blob/master/WickedEngine/wiTerrain.cpp) uses terrain chunks and sparse textures. [Alpine Lake](https://github.com/Leonxlnx/procedural-alpine-lake) illustrates the detail possible with a limited terrain footprint. The saved OpenEarthVR GlobeView loads photogrammetry with pre-existing lighting. That approach complicates changing the sun.

## Data credits

- [Copernicus DEM](https://registry.opendata.aws/copernicus-dem/), accessed 2026-12-14. Produced using Copernicus WorldDEM-30 and WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA. All rights reserved.
- [ESA WorldCover](https://esa-worldcover.org/en/data-access), CC BY 4.0. © ESA WorldCover project 2021. Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium. Reprojected, filtered and gap-filled for display.
- [USGS National Map](https://www.usgs.gov/faqs/what-sources-were-used-imagery-national-map-services), USDA NAIP imagery. Swiss imagery © [swisstopo](https://www.swisstopo.admin.ch/en/terms-of-use-free-geodata-and-geoservices). Only local luminance contrast is transferred.
- Rejected building trials only. [Overture Maps Foundation](https://docs.overturemaps.org/attribution/), release 2026-11-18.0, including © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), ODbL. No building data in the launcher or repository.

## Other launch checks

The same 1080p profile prepared Cape Town in 30.24 s and the Sahara in 31.60 s on the pod with some regional inputs cached. Mount Fuji took 70.42 s from a new location. Cape Town gains a clearer street pattern than pass 1 but still has flat roofs. The desert shows a distinct transition to softer detail in the distance. Fuji has strong colour variation in the snow. Compare further dates before attributing this to the material or to the optical composite.
