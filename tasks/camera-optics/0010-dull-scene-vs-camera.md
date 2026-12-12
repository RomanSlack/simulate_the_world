---
id: camera-optics-0010
layer: camera-optics
title: Quantify "everything is so dull" against the photos, split scene vs camera, fix the camera part
status: review
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-11
depends: [camera-optics-0003, camera-optics-0009, terrain-0018]
metric: display chroma and local contrast by region vs the matched photos
---

## Goal

Owner feedback (2026-12-11): "everything is so dull in all these". Measure "dull" against the matched photos (vv014 at its solved pose, the owner view against vv007, and vv003, vv010, vv002 from 0003), in radiance and in display:
- global contrast (p95/p5) and local contrast at 2 to 64 px;
- saturation and chroma by region (sky, vegetation, rock, shade);
- sky saturation (the photo sky is about 8 b* bluer: is that a polariser, AOD or our sky model?);
- black level and flare.

Split the gap into scene and camera. Scene parts go to their owners through the lead, with numbers. Camera parts are fixed here (tone-curve contrast, chroma handling in DoRF, a meter that lifts dark scenes by 1 stop). Every change keeps the Dive and orbit_shots_check. Gallery: engine | photo side-by-sides.

## Acceptance

- A table per view and region: photo vs engine, display and linear, with the split stated.
- Camera changes reduce the display gap on held-out views (not on views that were used to tune them), and pass orbit_shots_check.

## Result (2026-12-11, claude-agent-camera3)

**"Dull" is almost all scene. The camera matches real cameras within the measurement on every axis tested, so no camera change was made.** Gallery 1014 shows the engine | photo pairs with the numbers.

Method:
- `tools/dull_shots.sh` renders every view (L40S, v4 pages) at auto exposure and at the photo's EXIF.
- `tools/dull_metrics.py` and `tools/dull_table.sh` compute the metrics. Both images are scaled to 1080 rows and classified with the same rules into sky, vegetation, rock/bare and shade. Metrics are computed in display (sRGB-decoded L*a*b*) and scene-linear.
- Engine scene-linear values come from inverting its exact chain. Photo values come from inverting the DoRF median curve at the EXIF exposure; DoRF tracks held-out cameras within 1.6 L* at p5 (camera-optics-0003).
- vv014 uses the solved pose (roll not applied).
- The owner view is compared with vv007, a different scene (shot from a train, through a window), so only its statistics compare.

### Ground: contrast and black level (scene)

| View | Ground Y p95/p5, display (photo / engine) | Same, scene-linear (photo / engine) | L* p1 (photo / engine) | Local contrast at 8 px, L* std (photo / engine) | Shade fraction (photo / engine) |
|---|---|---|---|---|---|
| vv014 | 30.7 / 17.3 | 10.4 / 6.1 | 7.4 / 8.4 | 2.98 / 2.10 | 0.09 / 0.13 |
| vv003 | 14.2 / 1.6 | 6.4 / 1.4 | 10.0 / 41.6 | 2.38 / 0.60 | 0.03 / 0.00 |
| vv010 | 27.1 / 1.9 | 8.5 / 1.5 | 6.0 / 31.9 | 2.76 / 0.69 | 0.06 / 0.00 |
| vv002 | 15.3 / 2.0 | 6.3 / 1.6 | 11.6 / 39.9 | 2.30 / 0.50 | 0.04 / 0.00 |
| owner vs vv007 | 19.2 / 4.1 | 7.1 / 2.9 | 13.3 / 31.5 | 3.41 / 1.57 | 0.05 / 0.00 |

The low contrast is already in scene radiance, so it is a scene gap and not a tone curve. Local contrast is 3 to 5x lower than the photos at every scale from 2 to 64 px. The valley views have no dark pixels at all, so the lifted black level is real, not flare: the ground is one uniform tan sheet without the city (roads, buildings, lawns, street trees, cars, cast shadows). Caveat (lead): the valley-floor photos show today's city, but our world is Natural Present with no city, so their floor C* and contrast numbers are only partly valid as targets. The no-shade, uniform-yellow-sheet finding holds for natural grassland too (sagebrush, shrubs, tree shadows, moist green swales, grey sage); the lead routes it to grass and ecology. Ground chroma is also wrong in kind, not too low:
- engine bare ground: C* 17 to 21, b* +16 to +20 (yellow);
- photo bare ground: C* 3 to 11 (concrete, gravel);
- photo vegetation: C* 19 to 26, against the engine's 12 to 18.

### vv014 (mountain)

- **Rock:** photo L* 63 (pale quartzite), engine 33. No rock exposure yet (geology-0001), so the frame has no highlights: L* p95 78 vs 58.
- **Shade:** photo b* +3 (green forest shade), engine b* -14 (blue). The shaded forest is lit mostly by sky, with too little green interreflection or canopy transmission.
- **Exposure:** at the photo's EXIF, every region of the photo implies 4 to 5x less radiance than the engine. The factor is the same for sky, vegetation and rock, so it is not a polariser signature (a polariser darkens sky relative to ground; here the photo's veg/sky ratio is 0.54 vs the engine's 0.72). This EXIF is not usable as an absolute anchor.

### Sky saturation, first pass (superseded by "Sky: settled" below)

| View | Sky b*, display (photo / engine) | Sky B/G, scene-linear (photo / engine) |
|---|---|---|
| vv014 | -43 / -37 | 2.36 / 1.89 |
| vv003 | -36 / -28 | 2.09 / 1.61 |
| vv010 | -36 / -23 | 2.19 / 1.46 |
| vv002 | -27 / -31 | 1.68 / 1.68 |

- **Engine vs physics:** at vv014 the engine sky matches libRadtran at AOD 0.05 (B/G 1.83 at 18 deg elevation, from rock1's lighting-gi-0010 table).
- **AOD:** at AOD 0.02 the engine reaches 1.74 (vv003) and 1.68 (vv010), about a third of the gap.
- **Camera boost:** dedicated cameras do not boost blue-sky chroma over the DoRF rendering. Their JPEG / DoRF C* ratio is 0.88 for blue (p25 0.72, p75 1.02; 100 raw.pixls.us scenes, `tools/hue_chroma.py`), and 0.87 to 0.88 for other hues. Phones do boost blue sky: 1.28, with L* -13.6 (HDR+).
- **Status:** the photo skies (Sony H300, Nikon D80) are 15 to 50% bluer in B/G than both libRadtran and the engine. Either those two cameras render sky more saturated than the population median, or the real days were cleaner than AOD 0.05 and something else in the physics differs. This is not settled; it needs AERONET AOD for 2016-06-20 and 2008-06-11, and a Rayleigh-only libRadtran sky at these geometries.

### Camera stages checked, no change

- **Metering:** auto EV100 vs the photos' EXIF EV100: vv003 15.00 vs 14.98; vv010 15.13 vs 15.07; vv002 14.62 vs 13.94 (engine 0.7 stop darker). The "1 stop lift" from 0009 was relative to white = 1, not relative to cameras.
- **Tone curve:** DoRF is the camera median (0003). Even a tone curve at the camera population's p25 could not turn a scene-linear p95/p5 of 1.5 into 6 to 8.
- **Chroma:** cameras render 0.88x DoRF chroma at all hues, so the engine is not under-saturated by the camera.

A camera-side contrast or saturation boost would hide the scene gaps and stop matching measured cameras, so I did not add one.

### Scene items for owners (through the lead)

1. **Valley floor content (terrain, ecology, urban):** ground scene-linear p95/p5 is 1.4 to 2.9 against 6 to 8.5 in the photos; local contrast is 3 to 5x low; there are no shade pixels; bare ground is C* 17 to 21 yellow where the photos show neutral C* 3 to 11 plus green lawns (C* 19 to 26).
2. **Rock exposure on Olympus (geology-0001):** rock L* 33 vs 63; it also moves the meter.
3. **Forest shade colour (lighting-gi, trees-conifer):** b* -14 vs +3.
4. **Sky B/G (atmosphere):** 1.46 to 1.89 vs 2.09 to 2.36, while the engine matches libRadtran at AOD 0.05. Check the day's AOD first.

### Sky: settled, it is the cameras (follow-up, 2026-12-11)

Tool: `tools/sky_color_lrt.py`. It runs libRadtran DISORT (16 streams, pseudospherical; setup from layers/atmosphere/tools/reference, ground albedo 0.15) at each view's place, time and view azimuth, in two variants: Rayleigh only, and OPAC continental clean at the day's AOD550. The day's AOD is from AERONET NEON_ONAQ daily L2 (`$STW_DATA/refs/valley-view/aeronet_NEON_ONAQ_daily_l2.csv`): 2016-06-20 0.039 (61 obs) and 2015-07-05 0.045 (30 obs). 2008 has no site, so vv014 uses the ONAQ June-July median for 2015 to 2025, 0.068 (p25 0.049, p75 0.098).

The quantity compared is the sky's linear Rec.709 B/G relative to the light on a sunlit grey card, which both the engine's AWB and a camera's AWB neutralise. It is sampled by elevation in the middle 40% of the frame. Engine renders are at the same AOD (`--aod 0.039`). Results in `$STW_DATA/derived/camera-optics/sky_color_lrt/report.json`.

| View, elevation | Rayleigh only | libRadtran, day AOD | Engine, same AOD | Photo (DoRF-linear) | Photo (sRGB-linear) |
|---|---|---|---|---|---|
| vv003 (H300) 10 deg | 2.01 | 1.82 | 1.73 | 2.01 | 2.15 |
| vv003 15 deg | 2.18 | 1.98 | 1.87 | 2.23 | 2.56 |
| vv010 (H300) 10 deg | 1.95 | 1.57 | 1.52 | 2.08 | 1.94 |
| vv010 20 deg | 2.20 | 1.68 | 1.65 | 2.17 | 2.18 |
| vv002 (H2) 15 deg | 2.13 | 2.00 | 1.95 (AOD 0.05) | 1.70 | 1.82 |
| vv014 (D80) 20 deg | 2.23 | 2.04 | 2.11 (AOD 0.05) | 2.38 | 2.47 |

- **Our sky against physics:** at the same AOD the engine is 2 to 6% below libRadtran in B/G at 10 to 25 deg, and R/G is 2 to 5% high. Near the horizon on the sunward side the gap is larger (vv010 at 6 deg: 1.23 vs 1.40, 12%). Some of this may be the engine's own grey-card light rather than the sky radiance: the AWB divides by the engine irradiance, not libRadtran's. That is small next to the photo gap.
- **The photos against physics:**
  - The two H300 photos (vv003, vv010) match a Rayleigh-only sky (no aerosol at all) within 4%, on a day when AERONET measured AOD 0.039 at ONAQ. ONAQ is a desert site, and the Salt Lake Valley is normally hazier than it, not cleaner.
  - The D80 photo (vv014) is bluer than Rayleigh-only (2.38 vs 2.23), and its R/G of 0.34 is below Rayleigh's 0.47. No unpolarised clear sky can do that.
  - The H2 photo (vv002) is 15% less blue than physics.
  - The photo-vs-physics differences scatter by camera: -15% to +30% against the day's AOD.
- **Verdict:** the 15 to 50% bluer sky comes from those cameras' colour rendering (and possibly a polariser on the D80 shot), not from our atmosphere. As measured in 0010, the camera population median does not boost blue (0.88x DoRF), so the engine should not copy these particular cameras.
- **Hand-off to atmosphere (minor, not a fix request):** engine sky B/G is 2 to 6% below libRadtran at matched AOD, and 12% below at 6 deg elevation toward the sun (vv010). Worth a look at the aerosol forward peak and at whether the AWB grey-card light matches libRadtran's global irradiance. There is no evidence for lowering the AOD.
- **Caveats:**
  - The photos' white balance is assumed to neutralise the sunlit grey card. Their concrete and rock read near neutral (b* +2 to +4).
  - A fixed daylight preset instead would change B/G by about 5 to 10%, not 30%.
  - Photo poses other than vv014 are estimates, good to about 2 deg in elevation.
