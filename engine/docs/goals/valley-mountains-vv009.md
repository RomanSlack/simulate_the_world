# Goal: the Wasatch from the valley matches photo vv009

**Owner priority (2026-12-12, via the lead):** all effort on the Valley View looking at the mountains. Run it like vv014 ([olympus-vv014.md](olympus-vv014.md)): one primary reference photo, a solved camera pose, a matched live-engine render at the photo's time, and a score we climb against.

- **Primary:** `$STW_DATA/refs/valley-view/photos/vv009.jpg`. Draper, about 370 m ENE of the FrontRunner station, looking ENE (60 deg true) at the Twin Peaks / Broads Fork granite (17 km) with Mount Raymond at left (23 km). It is crisp, from July, and shows the granite slabs in detail. (Lone Peak and Olympus, named in earlier notes and the Commons caption, are outside the frame.) Wikimedia, An Errant Knight, CC BY-SA 4.0. Sony DSC-H300 at 10.8 mm. EXIF 2016-07-06 14:36:29, read as MDT, so 20:36 UTC.
- **Second:** `vv001.jpg`, West Jordan City Center station looking ENE at Mount Olympus (15 km) and Mount Raymond (20 km); Twin Peaks is outside the frame. Same author and licence. Sony DSC-H2 at 19.2 mm. EXIF 2015-07-05 17:21:50, read as MDT.

## Scorecard (bench/mountains)

One command per view, from the repo root:

```sh
bench/mountains/run.sh vv009 NAME [extra stw flags]
```

This renders the live engine (`apps/stw --stand`) at the view's solved pose and time on the pod. It then scores the render locally against the photo and writes `out/mountains/NAME/vv009.{json,jpg}`; the jpg is the contact sheet (photo, render, scored region).

**Pose.** `bench/mountains/resect_global.py` searches every eye on a grid exhaustively (DEM horizon, every heading and pitch, roll fixed 0) against the 5 m lidar DEM and scores the median skyline residual; `resect.py` holds the skyline finder that works on hazy blue ridges. `bench/mountains/horizon.py VIEW RENDER OUT.jpg` draws the DEM horizon at the solved pose over the photo and the render: **always look at it**, a low residual alone is not a pose. The solved pose and the region are kept in `bench/mountains/views.json`.

| View | Eye | Heading / pitch | Lens | Skyline residual | How |
|---|---|---|---|---|---|
| vv009 | 40.518969, -111.900714, 1.7 m | 60.40 / -5.85 deg | EXIF 10.8 mm (fov_v 24.18) | median 3.9 px, p90 14.5 | 50 m grid within 800 m of Draper station (caption: "on the tracks east of the Draper station") |
| vv001 | 40.604731, -111.934960, 1.7 m | 69.55 / -0.10 deg | 1.10 x EXIF 19.2 mm (fov_v 11.68) | median 13.3 px, p90 about 220 (catenary wires) | 50 m grid within 300 m of the station, focal scanned 0.8 to 1.2 x |

Dead ends: the unconstrained vv009 search found 4.6 px at an eye 1.5 km east where a foothill 2 km away formed the horizon (the render showed near slopes; rejected on the overlay). vv001's free-eye best at the EXIF focal sat 1.9 km east of the station (15.5 px); a 10% longer lens at the station fits better (13.3 px), so the EXIF focal is likely off. vv001's left third still shows the DEM ridge up to about 60 px above the photo's. Checked and ruled out: roll (a free roll and focal fit at the station gives -0.28 deg and runs the focal into its 1.25x bound at a worse 19.9 px median) and the frame edges (the far-left columns, where the horizon is a ridge 17.7 km out, agree). The mismatch sits where the horizon is Olympus's NW ridge at 14.5 km (E 434100 N 4501400): the DEM puts it about 0.25 deg (about 60 m) higher than the photo shows. Still open; the scorer now drops pixels where the DEM sees sky, so the gap no longer scores render sky as mountain.

vv009's eye height: 6 m fits as well as 1.7 m (3.83 vs 3.93 px). With atmosphere-0015's finding that much of the photo's blue veil is not explained by any surface, the photo may have been shot from a train through a tinted window (the eye then about 4 m up).

**Photo-day conditions (ADR 0035).** Each view carries `aod550` (MERRA-2 at the photo hour: vv009 0.075, vv001 0.11; vv014 none, so the engine default 0.050) and `neutral` boxes on sunlit grey objects. `render.sh` passes `--aod`; `score.py` reports the photo's cast from the boxes and scores the photo white-balanced on them (the score to climb) and as shot. vv009: wall panels g/r 1.36, b/r 1.39 (the ballast reads 11% bluer in b/r, over ADR 0035's 5% agreement, so it is left out). vv001: ballast and a concrete footing g/r 0.95 to 1.01, b/r 0.84 to 0.91 (near neutral). **vv001 is the haze reference; vv009's colour is down-weighted** until the window question is settled (atmosphere-0015); vv009 structure and rock brightness still count.

**Time and sun.** Both EXIF times have no time zone; they are read as MDT (UTC-6), which puts the sun at about 14:36 (vv009, sun high in the SSW) and 17:21 (vv001, sun in the WSW, west faces lit). Both photos show lit west-facing faces and short shadows consistent with that; the sun was not solved from shadows separately.

**Region.** Mountains only. The view's polygon runs from the skyline to the mountain foot, with the city and valley floor out. Excluded polygons cover trees, walls, roofs and poles in front of the mountains, plus the photo's sky and thin wires (found automatically). The same pixels are scored in both images.

**Scores.** Decoded to linear, with Rec. 709 luminance Y and CIELAB:

| Score | Definition |
|---|---|
| Luminance | Y p5, p50, p95 (and L*) |
| Contrast | Y p95/p5 and std(Y)/mean(Y) |
| Chroma | mean C*ab, a*, b* |
| Gully/rib contrast | std of the luminance band-pass at 4-16 px and 16-64 px over mean Y; plus the aligned structure correlation of photo and render band-pass (the same ribs light up) |
| Haze | per distance bin (DEM ray-cast from the pose): mean Y, std(Y)/mean(Y), mean C* |

## First scores (2026-12-12, main + `--trees --forest --rock`, L40S, materials analytic)

`bench/mountains/run.sh VIEW first`. Ratio = render / photo, on the mountain region only.

| Score | vv009 photo | render | ratio | vv001 photo | render | ratio |
|---|---|---|---|---|---|---|
| Y p5 | 0.192 | 0.122 | 0.64 | 0.158 | 0.142 | 0.90 |
| Y p50 | 0.243 | 0.194 | 0.80 | 0.194 | 0.219 | 1.13 |
| Y p95 | 0.380 | 0.282 | 0.74 | 0.352 | 0.380 | 1.08 |
| Y p95/p5 | 1.99 | 2.32 | 1.17 | 2.23 | 2.67 | 1.20 |
| std/mean Y | 0.236 | 0.259 | 1.10 | 0.325 | 0.299 | 0.92 |
| C* mean | 25.8 | 7.0 | 0.27 | 12.8 | 10.1 | 0.79 |
| b* mean | -25.5 | -5.2 | 0.20 | -11.3 | -9.4 | 0.83 |
| relief 4-16 px | 0.076 | 0.090 | 1.19 | 0.113 | 0.087 | 0.77 |
| relief 16-64 px | 0.090 | 0.101 | 1.11 | 0.107 | 0.109 | 1.03 |
| structure corr 4-16 / 16-64 px | | 0.01 / 0.06 | | | 0.00 / 0.23 | |

What it says:
- **vv009 haze is the biggest gap.** At 9 to 25 km the photo is a blue veil (C* 24 to 27, b* -25) brighter than the render; the render keeps terrain colour (C* 6 to 7) and is 20 to 36% darker. Aerial perspective at 12 to 25 km is far too weak (or the photo's 2016-07-06 air was unusually hazy: both are possible; vv001 at 15 km is much closer to its photo in C*, 0.79).
- **The granite slabs are missing.** The photo's p95 (bright white slabs) is 26% brighter than the render in vv009; the render's rock is brown-grey and its contrast comes from shading, not albedo.
- **Fine structure does not line up** (correlation 0.00 to 0.06 at 4-16 px; 0.23 at 16-64 px in vv001): the gully and rib pattern at the scale of 50 to 200 m on the ground is generated, not measured, or misplaced. vv001 shows square rock-cover patches (the rock field's cell edges) that the photo does not have.

Pairs for ai-0004 / research 09 are in `$STW_DATA/refs/pairs/{vv009,vv001}/` (photo, beauty, region, sky and wire masks, DEM depth and ENU normals, and the debug views the app can dump: levels, rock cover and coverage, sun and sky visibility, no-albedo, stand cover). The app has no G-buffer dump (no engine depth, normal, albedo or material id); `pair.json` records that.

## Scores at photo-day conditions (ADR 0035, 2026-12-12, same build, L40S)

`bench/mountains/run.sh VIEW first` with `aod550` and the photo white-balanced on its neutral boxes. Ratio = render / photo (white-balanced). This replaces the first table for climbing; the two are not comparable.

| Score | vv001 photo | render | ratio | vv009 photo | render | ratio | vv014 photo | render | ratio |
|---|---|---|---|---|---|---|---|---|---|
| Y p5 | 0.159 | 0.172 | 1.08 | 0.197 | 0.131 | 0.66 | 0.016 | 0.024 | 1.49 |
| Y p50 | 0.194 | 0.224 | 1.16 | 0.251 | 0.195 | 0.78 | 0.099 | 0.111 | 1.12 |
| Y p95 | 0.315 | 0.325 | 1.03 | 0.396 | 0.274 | 0.69 | 0.542 | 0.553 | 1.02 |
| std/mean Y | 0.284 | 0.198 | 0.70 | 0.238 | 0.227 | 0.95 | 1.034 | 0.933 | 0.90 |
| C* mean | 16.4 | 10.6 | 0.65 | 23.2 | 6.9 | (0.30) | 12.6 | 12.6 | 1.00 |
| b* mean | -15.5 | -10.3 | 0.66 | -23.2 | -5.6 | (0.24) | 9.5 | 5.2 | 0.55 |
| relief 4-16 px | 0.114 | 0.062 | 0.55 | 0.077 | 0.080 | 1.04 | 0.341 | 0.362 | 1.06 |
| relief 16-64 px | 0.106 | 0.079 | 0.74 | 0.093 | 0.088 | 0.95 | 0.298 | 0.243 | 0.81 |
| structure corr 4-16 / 16-64 | | 0.00 / 0.24 | | | 0.01 / 0.07 | | | 0.02 / 0.21 | |

vv009 colour in brackets: down-weighted (see above). vv014: AOD default (no photo-day value yet), no neutral boxes (no grey object in frame), eye 5 m as in terrain-0018.

What changed and what it says:
- **vv001 (haze reference):** the photo-hour aerosol (0.11) brightens and flattens the render's range: contrast std/mean 0.30 to 0.20 (photo 0.28) and fine relief 0.087 to 0.062 (photo 0.114). White balance on the ballast and footing makes the photo bluer (C* 12.9 to 16.4) because the camera was slightly warm (b/r 0.87). So at the measured aerosol the engine's mountains are too flat and not blue enough at 15 km. The boxes disagree by 7 to 8% (ballast vs concrete footing), over ADR 0035's 5%: treat vv001's WB colour as plus or minus 8%.
- **vv009:** brightness and rock highlights unchanged by the aerosol (p95 0.69); its structure scores are close (relief 1.04 / 0.95) but the pattern does not line up (0.01 / 0.07).
- **vv014** (pair only; its climb is valley-view-0003): p95 and chroma match; dark end 1.49x too bright (shadowed trees and gullies), coarse relief 0.81.
- The "render sky in region" share for vv001 reads 0.23 at AOD 0.11: the hazy range now passes the bright-blue test, so that diagnostic is unreliable on hazy renders (the DEM-sky mask, not it, keeps sky out of the scores).

Follow-up tasks: render-core-0014 (G-buffer dump for the pairs), geology-0008 (granite slab brightness, vv009 p95), geology-0009 (rock-cover cell squares, vv001; check terrain5's v21 rock masks first). Haze belongs to the atmosphere agent (atmosphere-0015 onward).

## Log

- 2026-12-12: goal set (lead, from the owner's priority change). forest1 builds the scorecard: vv009 pose first, then vv001.
- 2026-12-12: poses solved (vv009 near Draper station, vv001 at West Jordan City Center with a 1.10x focal); views corrected (vv009 is Twin Peaks / Broads Fork, vv001 is Olympus / Raymond); first scores above; gallery 1345 to 1348.
- 2026-12-12: ADR 0035 applied (aod550, neutral boxes, white-balanced photo score); DEM-sky mask in the scorer; vv014 pair; resect_photo.py fixes; vv001 left-third diagnosis (Olympus NW ridge, not roll); tasks render-core-0014, geology-0008, geology-0009; gallery 1370 to 1372.
