# Goal: a lush summer alpine basin from the air (Albion Basin, then the High Uintas)

**Owner request (2026-12-12):** visually hill-climb a lush summer alpine scene seen from the air, in the spirit of the procedural film github.com/Leonxlnx/watershed (its `docs/03-basin.jpg`: an aerial view of a peak, a turquoise lake, conifer forest and meadows, low side light). Ours is a real place inside our data, measured against real photos. Task: [valley-view-0005](../../tasks/valley-view/0005-alpine-basin-aerial.md).

## Phase 1: Cecret Lake and Albion Basin (upper Little Cottonwood Canyon)

**Why this basin and not Lake Blanche.** Wikimedia Commons has 58 photos of Cecret Lake from one July afternoon (2023-07-21, 13:46 to 13:59 MDT, claralieu, CC BY 2.0, Canon EOS Rebel T6i with EXIF focal length), plus a CC0 July 2009 shot (turquoise water) and a public-domain USFS July 2017 meadow shot. The open-licence Lake Blanche photos are from 16 June 2018 (snow still on the ridges) or an undated 2014 shot. Both basins are inside the v4 1 m lidar pages and the ecology AOI. Cecret Lake (3,006.6 m orthometric on the 5 m DEM, 40.5713 N 111.6219 W) sits under the Devils Castle ridge and Sugarloaf (3,349 m).

**No open aerial photos exist** for either basin, so the scored views are shore and trail photos with poses solved from the DEM, and the aerial view is a showcase render (`aerial_sw` in `bench/alpine/views.json`, not scored) whose look follows from fixing what the ground views measure.

### Reference photos

`bench/alpine/photos.manifest.json` lists each photo's source page, author, licence, camera, focal length, UTC time and photo-hour aerosol. The images sit in `$STW_DATA/refs/alpine/photos/` (downscaled to 1920 px, evaluation only, never read by the engine). Selected: ab015, ab031, ab043, ab048, ab055, ab056, ab060 (2023-07-21), ab081 (2017-07-29 meadow); ab037 (2009-07-30, CC0, turquoise water) did not resect (10.6 px: trees on a 1 to 3 km skyline) and is out of views.json for now, ab082 (2023-09-18, outside July to August, kept as a late-season check), ab022 (no sky, not resectable).

**Photo-day conditions (ADR 0035).** MERRA-2 AOD at 550 nm via NASA POWER hourly at the photo hour, 40.57 N 111.62 W: 0.10 (2023-07-21 19 to 20 UTC), 0.10 (2009-07-30 20 UTC), 0.09 (2017-07-29 15 UTC), 0.16 (2023-09-18 17 UTC). EXIF times read as MDT (UTC-6). No neutral boxes yet: the pale granite slabs on the shore are candidates, but they are pinkish, not grey.

### Pose

`bench/alpine/resect.py`: exhaustive heading and pitch search for every eye on a grid (DEM horizon over 360 deg from the 5 m lidar DEM), then least squares over eye, heading, pitch and roll, focal fixed from EXIF. The skyline comes from `bench/alpine/skyline.py` (sky = blue or white cloud; bench/mountains' brightness-drop finder stops at the bottom of a cumulus).

**Lesson (ab015):** a skyline-only fit found a 2.5 px pose on a knoll 5 m above the water, 30 m from the true spot. From there the far shore rises 19 m into the view and the render showed a grass mound where the photo shows the lake. The skyline cannot separate eyes tens of metres apart when the ridge is 600 m away. `--shore LEVEL REACH` keeps only eyes within REACH metres of DEM cells at the lake level: ab015 then solves at 2.8 px median, 1.2 m above the water, and the DEM lake lands on the photo's lake (waterline within a few pixels at the far shore). **Always check the lake or another near feature, not only the skyline** (`geom.py` draws both).

### Scorecard

```sh
bench/alpine/run.sh NAME VIEW...        # renders on the pod in one session, scores locally
```

`score.py`: the same pixels in photo and render (DEM hit, not photo sky, outside `exclude`), render scaled so its land median Y equals the photo's (scale reported), then per-pixel classes from colour rules (water from the DEM, snow, shadow, conifer, meadow, rock), class fractions per distance band, a layout error (mean class-fraction difference over a 6 x 4 grid), mean CIELAB per class, luminance percentiles, band-pass relief and its structure correlation.

### Baseline scores (2026-12-12, main at 7cc1f8ff plus this branch's bench, L40S, `--trees --forest --rock --materials analytic --warm 400`, photo-hour AOD)

`bench/alpine/run.sh base ...`. Photo / render pairs; ratios are render over photo after the land-median exposure match. The second exposure figure is the photo / render ratio on clear blue sky: the photo's land is 0.2 to 0.7 times the render's while its sky is 1.6 to 3.8 times the render's, so the render's land is 3 to 15 times too bright relative to its sky (bright tan ground where the photos have dark forest and shade).

| View | layout err | exposure land / sky | conifer | meadow | snow | Y p95 | std/mean Y | relief 16-64 px | structure corr |
|---|---|---|---|---|---|---|---|---|---|
| ab015 | 0.179 | 0.69 / 2.91 | 0.054 / 0.121 | 0.014 / 0.001 | 0.017 / 0.001 | 0.55 | 0.87 | 0.74 | 0.09 |
| ab031 | 0.224 | 0.58 / 2.38 | 0.050 / 0.084 | 0.020 / 0.000 | 0.016 / 0.000 | 0.44 | 0.77 | 0.68 | 0.06 |
| ab043 | 0.115 | 0.31 / 1.61 | 0.059 / 0.036 | 0.009 / 0.000 | 0.002 / 0.000 | 0.34 | 0.67 | 0.55 | 0.11 |
| ab048 | 0.232 | 0.25 / 1.84 | 0.090 / 0.032 | 0.008 / 0.000 | 0.003 / 0.000 | 0.31 | 0.64 | 0.52 | 0.10 |
| ab055 | 0.195 | 0.20 / 3.79 | 0.047 / 0.001 | 0.003 / 0.000 | 0.004 / 0.000 | 0.39 | 0.54 | 0.38 | 0.05 |
| ab056 | 0.288 | 0.50 / 2.90 | 0.072 / 0.057 | 0.005 / 0.000 | 0.010 / 0.000 | 0.43 | 0.70 | 0.65 | 0.04 |
| ab060 | 0.129 | 0.27 / 1.96 | 0.015 / 0.029 | 0.001 / 0.000 | 0.010 / 0.000 | 0.22 | 0.57 | 0.55 | 0.07 |
| ab081 (meadow) | 0.556 | 0.63 / 0.60 | 0.419 / 0.232 | 0.260 / 0.004 | 0.025 / 0.000 | 0.26 | 0.44 | 0.55 | 0.07 |
| ab082 (Sept) | 0.429 | 1.09 / 0.94 | 0.164 / 0.389 | 0.113 / 0.227 | 0.075 / 0.012 | 0.65 | 0.85 | 0.85 | 0.05 |

Mean layout error over the seven July lake views 0.194, ab081 0.556. The class rules are crude (one colour rule set for both images), so read the class shares together with the contact sheets (gallery 1520 to 1524), not alone. Not measured yet: the render-to-render noise floor of these numbers (one render per view).

### Ranked gaps

1. **No lake.** Cecret Lake is not a water body in the engine: water-lakes found lidar tarns only within 5 km of Broads Fork Twin Peaks. In the July views 23% of scored pixels are lake (up to 53%), and the render draws them as ground (L* 30 vs 41) with trees and, under `--grass`, dry straw standing in the water. The lidar surface is flat (16,000 m2 within 0.35 m at 3,006.6 m orthometric), so the same flat-lidar detection over the whole v4 region should find it, with Lake Mary, Martha, Catherine, Red Pine, White Pine and Silver Lake. Tarn colour: the 2023 photos read L*a*b* 41 / -3 / +13 (green-brown, shallow, rocky bed); the 2009 CC0 photo is turquoise. Owner: water-lakes. Tree placement must also respect the water mask (trees-conifer, trees-broadleaf).
2. **Lush ground cover.** Meadow share 0 to 0.4% in the render vs 1 to 2% at the lake and 26% in the ab081 meadow; the render's ground is one tan texture (a* 0, b* +11) where the photos show pale pinkish granite slabs (a* +5, b* +6) and green forb meadow (a* -9 to -18). Owners: terrain albedo (v4-june, 30 m HLS), ecology (community at Albion), grass (its blades are dry straw), geology and materials (granite slabs).
3. **Forest density and placement follow the date's albedo set.** Near-conifer placement reads the albedo set chosen by `--utc` (`apps/stw/src/engine.rs`, `forms_table(&near, &june, centre_doy)` and `NearPlacement.albedo`): 7,871 extra crowns within 3 km on the June set vs 165,296 on the fall set at the same spot. The June set leaves the lakeside spruce-fir band nearly empty (conifer share at 0 to 150 m 0.011 vs 0.074 in the photos); the fall set covers the talus under Sugarloaf with forest (ab055 layout error 0.195 to 0.464). Owner: trees-conifer.
4. **Contrast, highlights and shaded rock.** Highlights (Y p95) 0.22 to 0.65 of the photo after exposure matching, std/mean 0.44 to 0.87, relief at 16 to 64 px 0.38 to 0.85, structure correlation 0.04 to 0.11; shaded cliffs are near black (L* 9 vs 14). Owners: geology (rock albedo and structure, as geology-0008 for vv009), lighting-gi (sky light in shadow).
5. **Summer snowfields.** 0.2 to 2.5% of the photos, none in the render. Owner: snow-ice.
6. **Clouds.** Every July photo has cumulus; `--clouds` is off by default for budget. It leaves the layout score unchanged and brings the sky closer (sky exposure ratio 2.91 to 2.10 on ab015).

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

- 2026-12-12: baseline scorecard over 8 Cecret views and the ab081 meadow, ranked gaps above, flag and date experiments (bench/alpine/experiments.jsonl); gallery 1521 to 1524.
- 2026-12-12: goal set from the owner's request; Cecret Lake chosen over Lake Blanche for July photos; 11 photos and manifest; resection with a shoreline constraint; first matched render ab015 (gallery 1520); Uinta data plan above.
