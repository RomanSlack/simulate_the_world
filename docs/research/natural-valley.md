# Looking south from Millcreek, 2026-12-14

## What belongs in the view

Use the 1700s as a guide to habitat before large-scale settlement. [South Salt Lake's history](https://www.utah.gov/pmn/files/1401581.pdf#page=77) describes Indigenous use of the valley over thousands of years. The [Forest Service review of early accounts](https://www.fs.usda.gov/rm/pubs/rmrs_gtr144.pdf#page=15) and [Salt Lake City's plant communities, section 2](https://www.utah.gov/pmn/files/1163449.pdf#page=14) support a mix of native grasses and shrubs. They do not resolve a particular hillside in 1750. The [baseline proposal](../decisions/0004-baseline-epoch.md) pairs reconstructed native communities with modern climate.

| Where to look | What to test in the live view |
|---|---|
| Dry ground at the eye | Bluebunch wheatgrass and shorter bunches overlap when viewed across the ground. Looking down should reveal uneven soil gaps, old stems, fresh growth and scattered gray-green shrubs. |
| Toward Mill Creek | Look for taller vegetation on moist ground, broken groups of cottonwood, box elder and willow, and openings between reaches. Test the channel position first. |
| East benches and foothills | Open slopes give way to darker Gambel oak patches and maple in draws. Keep dry openings between patches. Check conifer silhouettes higher up against [vv014](../goals/olympus-vv014.md). |
| High Wasatch | Compare exposed rock with snow retained in upper basins. Look for cloud edges passing behind the skyline and shade crossing slopes. |

The [bluebunch photo](https://commons.wikimedia.org/wiki/File:Pseudoroegneria_spicata_(5048931049).jpg) shows changes in bunch height and fine straw against green leaves. [Antelope Island](https://commons.wikimedia.org/wiki/File:Antelope_Island_State_Park,_Utah12.jpg) shows how abruptly color and density change at a wet margin. Use those structures as analogs only. Exclude utility lines, paths and the island's saline shoreline from ground scoring. Credits and licenses are in `$STW_DATA/refs/valley-view/grass/targets/manifest.jsonl`.

## What the map says

Run `/data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/valley_view.py` from the repository root. The [census](../../layers/ecology/tools/valley_view.py) counts equal-area 30 m cell centers by geodesic distance and bearing from the [owner pose](../goals/valley-view.md), 156 degrees with a 40 degree vertical field at 16:9. It ignores terrain occlusion. These are land area shares. They cannot tell us how much of the picture should be green or how much ground is covered by shrubs.

| Distance | Cells | Steppe in raw BpS | Steppe after city correction | Steppe in v2 dominant map | Riparian community 12 in v2 |
|---|---:|---:|---:|---:|---:|
| 0 to 300 m | 55 | 78.18% | 100.00% | 100.00% | 0.00% |
| 300 m to 1 km | 582 | 89.69% | 94.16% | 94.33% | 5.33% |
| 1 to 3 km | 5,113 | 91.77% | 96.42% | 96.44% | 0.92% |
| 3 to 10 km | 58,056 | 61.09% | 68.79% | 68.83% | 4.90% |

Steppe here means [community 0](../../layers/ecology/data/community_ids.csv). [Ecology 0009](../../layers/ecology/tools/bps_envelope.py) already removed the 12 suspect oak cells nearest the viewer. The first mapped strip of community 12 on the center bearing is about 730 m away. Verify its course against early survey records before tuning tree numbers. The [13.5% tree share](../../tasks/ecology/0010-riparian-gallery-cover.md) averages succession stages and does not measure mature canopy along a channel.

**First vegetation test.** Hold the camera and exposure fixed. Compare bare soil gaps and the spread of tuft heights at 5, 30 and 90 m, then walk that transition in both directions. The [steppe profile](../../layers/grass/src/species.rs) uses four grasses and fixed late-June curing fractions. Check the loss of spring green and the drop in shrub silhouettes separately. Measure gap fraction with and without the shrub pass before changing density. Repeat at another dry bench. Reserve the creek transect to check that increasing contrast on dry ground leaves the wet corridor distinct.

## Spring replay

The original June control has little remaining high snow. The December control buries the valley floor as well. For both bare grassland and a snowy skyline, use **May 10, 2012 at 21:00 UTC**. The desktop data tree now contains a snow field and an ERA5 snapshot for this hour. The owner can launch from the repo root with the existing script.

```sh
tools/valley-view-live --utc 2012-05-10T21:00 --snow --shrubs --clouds-snapshot era5-2012-05-10T21
```

The launcher supplies trees, grass, clouds and the same viewpoint. The explicit snapshot matters. [Stand mode](../../apps/stw/src/main.rs) searches for a derived `-blcu` field and otherwise falls back to June 25 at 18 UTC. The first run may need to solve the cloud calibration. Check the loaded ID in `$STW_DATA/live/last.log`. Keep the date fixed during comparisons.

- **Snow.** Using the [engine sampler](../../layers/snow-ice/src/field.rs) formula on the packed field gives 0 m at the eye, 0.95 m at the [Dive summit](../../bench/paths/dive-orbit-to-summit.path.toml) and 0.41 m near Lone Peak (40.526, -111.755). The approximately 1 km grid misses individual gullies. The model overestimates visible snow against 7,189 clear Aqua cells in the local area, averaging 4.82% against 1.44%, with 3.98 percentage points mean absolute error. The old December fit was held fixed.
- **Sky.** The nearest ERA5 grid column (40.75, -111.75) has 34.1% high cloud, about 11.0 to 12.4 km above the ellipsoid, and zero low or middle cover. Expect thin ice cloud there. The grid is a quarter degree, too coarse to establish the position of a cloud over one summit. Keep the June [cumulus variant](../../pipeline/clouds/bl_cumulus.py) as a separate test.
- **Season.** The nearest available [land color](../../layers/terrain/src/albedo.rs) is June, centered on day 173, 42 days later than this view. Broadleaf trees are in leaf. Grass curing still represents late June. A spring weather match leaves a vegetation timing error.

## Reproduce the inputs

Keep data outside git. Start from the desktop's existing SNODAS May 1 to 11 windows, December fit, regional BpS and EGM2008 grid. The [IMS archive](https://noaadata.apps.nsidc.org/NOAA/G02156/GIS/4km/2012/ims2012131_4km_GIS_v1.2.zip) goes in `$STW_DATA/raw/snow/ims/`. Use the snow and cloud Python environments with their respective pipelines. Skip completed builds. For the pod, transfer the two derived products with `STW_PUSH_DATA` before replay.

```sh
export STW_DATA=${STW_DATA:-/data/stw}
day=2012-05-10
snow="$STW_DATA/.venv/bin/python"
cloud="$STW_DATA/tools/venv-clouds/bin/python"
snap="$STW_DATA/derived/clouds/snapshots"
"$snow" -I pipeline/run.py snow.modis fetch "$day" "$day"
"$snow" -I pipeline/run.py snow.modis grid "$day" "$day"
"$snow" -I pipeline/run.py snow.build "${day}T21:00" 20261207T2030
"$cloud" pipeline/clouds/fetch_day.py "$day" --hours 21-21 --workers 4
"$cloud" pipeline/clouds/build_snapshot.py "$day" --hours 21-21 --out "$snap"
"$cloud" pipeline/clouds/inspect_snapshot.py "$snap/era5-${day}T21.stwc" 40.701214 -111.858794
```

The snow metadata and cloud manifest record checksums and provenance. Snow inputs are [SNODAS](https://doi.org/10.7265/N5TB14TC), [MODIS Aqua](https://doi.org/10.5067/MODIS/MYD10A1.061) and [IMS](https://doi.org/10.7265/N52R3PMC). The cloud snapshot contains modified Copernicus Climate Change Service information for 2012 from [ERA5](https://doi.org/10.24381/cds.bd0915c6) via Google ARCO-ERA5. Neither the European Commission nor ECMWF is responsible for this use.
