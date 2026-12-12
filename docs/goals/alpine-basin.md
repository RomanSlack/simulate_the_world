# Goal: a lush summer alpine basin from the air (Albion Basin, then the High Uintas)

**Owner request (2026-12-12):** visually hill-climb a lush summer alpine scene seen from the air, in the spirit of the procedural film github.com/Leonxlnx/watershed (its `docs/03-basin.jpg`: an aerial view of a peak, a turquoise lake, conifer forest and meadows, low side light). Ours is a real place inside our data, measured against real photos. Task: [valley-view-0005](../../tasks/valley-view/0005-alpine-basin-aerial.md).

## Phase 1: Cecret Lake and Albion Basin (upper Little Cottonwood Canyon)

**Why this basin and not Lake Blanche.** Wikimedia Commons has 58 photos of Cecret Lake from one July afternoon (2023-07-21, 13:46 to 13:59 MDT, claralieu, CC BY 2.0, Canon EOS Rebel T6i with EXIF focal length), plus a CC0 July 2009 shot (turquoise water) and a public-domain USFS July 2017 meadow shot. The open-licence Lake Blanche photos are from 16 June 2018 (snow still on the ridges) or an undated 2014 shot. Both basins are inside the v4 1 m lidar pages and the ecology AOI. Cecret Lake (3,006.6 m orthometric on the 5 m DEM, 40.5713 N 111.6219 W) sits under the Devils Castle ridge and Sugarloaf (3,349 m).

**No open aerial photos exist** for either basin, so the scored views are shore and trail photos with poses solved from the DEM, and the aerial view is a showcase render (`aerial_sw` in `bench/alpine/views.json`, not scored) whose look follows from fixing what the ground views measure.

### Reference photos

`bench/alpine/photos.manifest.json` lists each photo's source page, author, licence, camera, focal length, UTC time and photo-hour aerosol. The images sit in `$STW_DATA/refs/alpine/photos/` (downscaled to 1920 px, evaluation only, never read by the engine). Selected: ab015, ab031, ab043, ab048, ab055, ab056, ab060 (2023-07-21), ab037 (2009-07-30), ab081 (2017-07-29 meadow), ab082 (2023-09-18, outside July to August, kept as a late-season check), ab022 (no sky, not resectable).

**Photo-day conditions (ADR 0035).** MERRA-2 AOD at 550 nm via NASA POWER hourly at the photo hour, 40.57 N 111.62 W: 0.10 (2023-07-21 19 to 20 UTC), 0.10 (2009-07-30 20 UTC), 0.09 (2017-07-29 15 UTC), 0.16 (2023-09-18 17 UTC). EXIF times read as MDT (UTC-6). No neutral boxes yet: the pale granite slabs on the shore are candidates, but they are pinkish, not grey.

### Pose

`bench/alpine/resect.py`: exhaustive heading and pitch search for every eye on a grid (DEM horizon over 360 deg from the 5 m lidar DEM), then least squares over eye, heading, pitch and roll, focal fixed from EXIF. The skyline comes from `bench/alpine/skyline.py` (sky = blue or white cloud; bench/mountains' brightness-drop finder stops at the bottom of a cumulus).

**Lesson (ab015):** a skyline-only fit found a 2.5 px pose on a knoll 5 m above the water, 30 m from the true spot. From there the far shore rises 19 m into the view and the render showed a grass mound where the photo shows the lake. The skyline cannot separate eyes tens of metres apart when the ridge is 600 m away. `--shore LEVEL REACH` keeps only eyes within REACH metres of DEM cells at the lake level: ab015 then solves at 2.8 px median, 1.2 m above the water, and the DEM lake lands on the photo's lake (waterline within a few pixels at the far shore). **Always check the lake or another near feature, not only the skyline** (`geom.py` draws both).

### Scorecard

```sh
bench/alpine/run.sh NAME VIEW...        # renders on the pod in one session, scores locally
```

`score.py`: the same pixels in photo and render (DEM hit, not photo sky, outside `exclude`), render scaled so its land median Y equals the photo's (scale reported), then per-pixel classes from colour rules (water from the DEM, snow, shadow, conifer, meadow, rock), class fractions per distance band, a layout error (mean class-fraction difference over a 6 x 4 grid), mean CIELAB per class, luminance percentiles, band-pass relief and its structure correlation.

## Phase 2: the High Uintas (data plan, not ingested)

The Uintas are outside today's detailed data: terrain v4 pages stop at 111.0 W (tiles x39 to x44), the ecology AOI at 111.55 W, the water-lakes region at 111.55 W. Copernicus GLO-30 on disk reaches 110 W (tiles W111 cover 111 to 110 W), so the western Uintas (Mirror Lake, Bald Mountain) already render at 30 m; Kings Peak (110.37 W) is in tile N40 W111 too.

| Data | Source (checked 2026-12-12) | Coverage and size | Use |
|---|---|---|---|
| 1 m lidar DTM | USGS 3DEP `UT_FEMA_FS_FlamingGorge_2020_B20` (478 tiles; full tiles about 80 MB, e.g. x51y451 at Mirror Lake 82 MB) and `UT_WestEast_B22` (685 tiles; x51y451 is only an edge fragment, 0.8 MB). Both list tiles x50 to x56, y451 to y452 (Mirror Lake to Kings Peak). | A first basin (Mirror Lake, Bald Mountain, Notch Mountain lakes, about 20 x 20 km, 4 to 6 tiles) is about 0.5 GB raw, about 2 GB of pages at L23 on the v4 scale (v4: 29 tiles, 7.6 GB) | terrain pages v5 region; resection DEM |
| Orthoimagery | NAIP Utah (0.6 m, 2021 and 2023), Planetary Computer `naip` | per basin a few GB raw | evaluation only (layout of forest, meadow, talus, water, snow from above, the aerial truth we lack in phase 1); not engine input under ADR 0004 / ecology principle 5 |
| Vegetation | LANDFIRE BpS and EVT (LF2016 Remap / LF 2022), FIA Utah plots in Duchesne and Summit counties | the same pipeline as ecology-0003/0005 with the AOI moved | community field for the Uinta basin: Engelmann spruce, subalpine fir, lodgepole pine (absent from the Wasatch AOI), alpine turf |
| Summer albedo | HLS v2.0 June to August (terrain-0017 tooling, `hls_fetch.py`, `hls_topo.py`) | per basin | terrain albedo set |
| Lakes | NHD HR waterbodies (Mirror Lake, Kings Peak tarns), Landsat C2 L2 for colour | small | water-lakes body pages; tarn colour |
| Snow in summer | SNOTEL Trial Lake (828) and Hayden Fork (517), SNODAS | small | snow-ice summer snowfields |
| Aerosol | MERRA-2 via NASA POWER, AERONET | small | photo-day conditions |
| Photos | Commons categories for Mirror Lake (Utah), Kings Peak, Bald Mountain (Utah), Naturalist Basin | to be searched | phase 2 references |

Order once phase 1 works: lidar and pages for one basin first (Mirror Lake and Bald Mountain: road access, so open-licence photos exist), then LANDFIRE and the community field, then lakes, then albedo. Each ingest is the owning layer's task (terrain, ecology, water-lakes), routed through the lead.

## Log

- 2026-12-12: goal set from the owner's request; Cecret Lake chosen over Lake Blanche for July photos; 11 photos and manifest; resection with a shoreline constraint; first matched render ab015 (gallery 1520); Uinta data plan above.
