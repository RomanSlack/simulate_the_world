# Spike S16: the Dive, orbit to the valley floor (fly-in video)

Task: [`tasks/spikes/s16-dive-flyin-video.md`](../../tasks/spikes/s16-dive-flyin-video.md). The owner asked to see a flight from orbit down into the valley. S16 flies S15's composite ([S15 README](../s15-valley-shot/README.md)) from 10,000 km to S15's hero view: standing on the Salt Lake Valley floor at 40.6005 N, 111.8215 W, eye 1.7 m, looking at Broads Fork Twin Peaks, 2012-06-25 01:30 UTC. It is a showcase, rendered offline on the pod's CPUs: **nothing in this video runs in real time today** (see "Cost" and "Real time").

## The flight

`s16 path` prints it. Camera always above S15's spot (vertical descent), at the frozen instant 2012-06-25 01:30:00 UTC (sun 15.0 deg at azimuth 288 at the spot; the evening terminator crosses the central United States).

| Preview time (s) | Height above ground | Heading, pitch, vertical FOV |
|---|---|---|
| 0 to 0.8 | 10,000 km, hold | north up, straight down, 60 deg |
| 0.8 to 4.0 | 10,000 to 100 km | straight down |
| 3.4 to 5.6 | 280 to 20 km | turns from north-up to face Twin Peaks (94.9 deg) while still looking down |
| 4.0 to 8.4 | 100 to 1 km | pitch -90 to -10 deg: the Wasatch front rises into view |
| 8.4 to 13.9 | 1 km to 1.7 m | pitch to S15's +5 deg, FOV narrows to S15's 40 deg |
| 13.9 to 15.4 | 1.7 m, hold | S15's hero framing |

Height is a monotone cubic (Fritsch-Carlson) in log10 height over time knots, about 0.45 decades per second in the middle: roughly twice the flight-camera Dive rate (k = 0.46 /s, 0.2 decades per second), because the preview is 15 s, not 43 s. Pitch, heading and FOV are monotone cubics in log height. The golden path `bench/paths/dive-orbit-to-valley.path.toml` ends 2 m from Twin Peaks' summit looking down at it, not on the valley floor looking up at it, so S16 uses its own path; the 1080p version stretches the same knots in time.

## What each part of the picture is

S16 is S15's code (copied into this spike, `src/main.rs` and `src/veg.rs`) plus what a moving camera from orbit needed. "Shipped layer" means the layer's own published CPU function or CPU reference path is called; none of these layers renders on the GPU in an engine frame yet, so every row is offline here.

| Element | Status | Where it shows | Notes |
|---|---|---|---|
| Terrain heights | **shipped layer** (`stw-terrain` pages and `eval`, CPU) | whole flight | ETOPO 2022 / Copernicus / 1 m lidar pyramid, ray-marched as in S15, vertex level from the pixel footprint (level 9 from orbit, 24 to 30 at the end). New in S16: rays above 6,500 m jump straight down to it |
| Sun direction, disc, irradiance | **shipped layer** (`stw-celestial`) | whole flight | one frozen instant |
| Sky, space view, aerial perspective | **shipped layer** (`stw-atmosphere` LUTs, `sky_radiance`, `medium`) with an S16 segment integral | whole flight | S15's sphere tangent at the spot is kept for the whole flight; S16 clips view segments to the top of the atmosphere and uses cosine-spaced steps so the same integral works from 1.7 m and from 10,000 km. The SLC regional column (ground 1,300 m, AOD 0.082) is used for the whole planet |
| Clouds (density) | **shipped layer** (`stw-clouds` `cloud_density`, ERA5 2012-06-25 T01 advected 30 min) | whole flight | calibrated over S15's 9 x 9 deg block only; elsewhere the raw snapshot cover (the layer's default) |
| Cloud lighting and march | **S15 stand-in** (written from the clouds README; clouds-0006 does not exist) | whole flight | S16 adds an eye above the shell, a per-frame shell sized to the horizon, steps capped at 1/16 of the shell depth, and ambient from the far-sky table away from the spot |
| Terrain and cloud shadows | **brute-force reference** (S15) | whole flight | what lighting-gi horizon pages and `clouds.shadow` should match |
| Sky light on surfaces | **brute-force reference** (S15, 2 rays per sample instead of 6) | whole flight | near the spot (40 km, fading out by 100 km) S15's camera-local sky map with clouds; farther away a clear-sky table over local sun elevation (new, S16), so the night side gets twilight, not Utah's evening sky |
| Surface colour, Wasatch | **spikes** S12 forest, S14 sage and oak, S10 talus, placed by S15's copy of the ecology README zones | within 80 km of the spot, fading to grey by 150 km | the zones are elevation rules for the Wasatch only, so they are not applied to the rest of the planet |
| Surface colour, rest of the planet | **placeholder**: the atmosphere layer's 0.3 grey default albedo | everything beyond 150 km | there is no land-cover or materials layer; from orbit every continent is grey under blue air |
| Ocean | **shipped layer functions** (`stw-ocean` Cox-Munk glint BRDF, Fresnel, deep-water band Rrs) on S16 stand-in geometry | orbit to about 100 km | flat water at the EGM2008 geoid wherever terrain is below it; wind fixed at 5 m/s from the west and chlorophyll at 0.1 mg/m^3 (no ocean state or climatology yet, ocean-0004); the `water.surface` pass (ocean-0005) does not exist |
| Great Salt Lake | **water-lakes Decision 1 level** (1,282.3 m orthometric) on the ocean's optics | 280 km down to the valley | inside a box around the lake; saline lake colour (water-lakes-0004) not used; Utah Lake and every other lake are missing |
| Observer | **shipped layer** (`stw-camera-optics` handheld program and `CameraObserver`, on llvmpipe) | whole flight | metering ignores pixels below 1e-3 cd/m^2 (black space) and is smoothed in time (Gaussian, sigma 0.4 s); both are S16 choices |
| Plants, rocks, ground detail near the eye, city, snow, moon, stars, night lights | **missing** | | as in S15 (Natural Present has no city lights; the night side is black) |

## Cost (L40S pod, CPU only)

Everything below is CPU time on the pod (its container is capped at 15.3 cores and is shared with other agents; S16 ran 14 rayon threads at nice 10). The L40S GPU is not used: the observer runs on llvmpipe, a few hundred ms per frame. Per-element seconds are summed over threads, from each frame's sidecar (`stats.py`); held frames (first 0.8 s, last 1.5 s of the preview timing) are rendered once and copied.

**Preview** (`740`): 640 x 360, 2 spp, 2 sky-light rays, Monte Carlo re-seeded every frame. 305 rendered frames, 5.6 CPU hours, 25 minutes wall.

| Band (height above ground) | frames | terrain primary | terrain sun visibility | sky-light occlusion | clouds along the view (incl. their aerial perspective) | atmosphere (sky, aerial perspective) | cloud shadows | surface materials | **CPU s per frame** | wall s per frame (mean, max) |
|---|---|---|---|---|---|---|---|---|---|---|
| B0 orbit, 10,000 to 200 km | 66 | 3.0 | 2.4 | 2.6 | 6.2 | 2.7 | 3.4 | 0.0 | **20** | 1.5, 2.9 |
| B1 200 to 10 km | 63 | 4.4 | 6.3 | 8.2 | 58.0 | 3.7 | 4.6 | 0.1 | **85** | 6.3, 14.4 |
| B2 10 to 1 km | 54 | 7.2 | 5.7 | 9.2 | 37.6 | 4.2 | 4.0 | 0.1 | **68** | 5.1, 21.6 |
| B3 1 km to 100 m | 49 | 9.2 | 6.3 | 9.0 | 30.5 | 4.6 | 3.7 | 0.1 | **63** | 4.7, 5.3 |
| B4 100 m to 1.7 m | 73 | 23.4 | 8.9 | 11.5 | 37.4 | 5.3 | 3.9 | 0.1 | **90** | 6.7, 14.0 |

The clouds are about half the cost everywhere below orbit (worst inside and just above the 9 km ice layer, 185 CPU s for one frame at 13 km). Per camera sample that is 20 to 90 CPU s / 460,800 samples = 0.04 to 0.2 ms of CPU; a 1080p frame at 1 sample per pixel is therefore 90 to 400 CPU s, about 10^4 times the whole 10 ms frame budget (CPU seconds against GPU milliseconds, so only an order of magnitude for where the work has to go, not a speed-up target). S15's 1080p 4 spp still took 182 s wall; S16's preview frames are 4 to 25 times cheaper per frame only because they have 18 times fewer samples and a third of the sky rays.

**1080p** (tag `hd`): 1920 x 1080, 1 spp, 3 sky-light rays, one fixed sampling pattern per pixel, 20 s (480 frames, about 410 unique). **Stopped by the lead at 176 rendered frames (down to about 9 km)**: showcase videos now come from the live engine (`apps/stw`), not offline renders. The frames are kept under `$STW_DATA/spikes/s16/hd/` on the pod; no 1080p video was encoded. Cost of what was rendered: 15.6 CPU hours, 1.1 h wall (14 threads, shared).

| Band (height above ground) | frames | terrain primary | terrain sun visibility | sky-light occlusion | clouds along the view (incl. their aerial perspective) | atmosphere (sky, aerial perspective) | cloud shadows | surface materials | **CPU s per frame** | wall s per frame (mean, max) |
|---|---|---|---|---|---|---|---|---|---|---|
| B0 orbit, 10,000 to 200 km | 86 | 15.1 | 12.3 | 19.4 | 23.2 | 12.0 | 15.3 | 0.2 | **97** | 7.2, 15.3 |
| B1 200 to 10 km | 82 | 23.7 | 33.6 | 66.2 | 309.3 | 19.2 | 23.8 | 0.6 | **476** | 34.6, 86.0 |
| B2 10 to 1 km (first 8 frames only, 10 to 9 km) | 8 | 37.0 | 42.0 | 98.7 | 853.0 | 23.3 | 27.6 | 0.7 | **1,082** | 78.0, 100.4 |

At 1080p the clouds dominate even more than in the preview: 65% of B1 and 79% of the first B2 frames (the camera is just above and inside the 9 km ice layer's view). Per sample that is 47 to 520 us of CPU, the same order as the preview. Extrapolating the preview's band ratios, the whole 1080p flight would have been roughly 40 to 45 CPU hours.

## What looks wrong, and why

- **Every continent is grey.** From orbit down to about 150 km from the spot the land is the atmosphere's 0.3 grey default: there is no land-cover, soil or materials layer. Measured land cover exists under `$STW_DATA/raw/esa_worldcover` (AOI tiles) but no layer turns it into reflectance; S16 does not invent one. The Wasatch colours fade in between 150 and 80 km from the spot; from 280 km down that blend is a soft ring of colour, not a seam, but it is not real.
- **Speckle near the terminator and on rough ground (aliasing, not a bug).** At 1 to 2 samples per pixel, a pixel is either in a terrain shadow or not; from 1,000 km at sun elevations of a few degrees, and on the lidar's sub-pixel relief at ground level, that shows as salt-and-pepper. S15 averaged it away with 4 spp. Shading rays and normals use twice the pixel footprint to soften it. The fix in an engine is filtered shadows (horizon pages or shadow maps with filtering), not more rays.
- **Grain.** Sky light is 2 rays (preview) or 3 rays (1080p) per sample, and a ray that is blocked by sunlit terrain carries much more light than one that sees the sky. Frame-to-frame differences on the valley floor were 23% of the mean with 2 rays and 14% with 8 (measured on frames 320 and 321). The preview re-seeds every frame, so the grain boils; the 1080p version keeps one pattern per pixel, so a still camera gives a still image and the grain moves only with the view.
- **Diving through the ice cloud (about 9 km, near 6.3 s in the preview).** The grey veil over the whole frame that disappears in about 4 frames is the camera passing through the base of the 9 km ice layer that S15 found over the valley at this hour, not a level-of-detail pop: above it you look down through it, below it it is behind the camera. Its flat, featureless look is the clouds layer's 2D coverage at these footprints (S15's open question on the 18:00 slabs).
- **The cumulus field from 50 to 20 km** reads as flat-topped, hard-edged patches (S15's cloud lighting with ERA5 cover; clouds-0006 lighting and clouds-0008 fit do not exist). Real fair-weather cumulus from above has bright domed tops and soft shadows.
- **Terrain level of detail.** No pops were found, by eye in the contact sheets or in the frame-to-frame difference series: the vertex level is chosen per sample from the pixel footprint, so a level change sweeps across the screen as a boundary with sub-pixel height differences instead of switching whole tiles, and the data levels are area means of each other. The mean frame-to-frame brightness changes by at most 0.3% per frame below 1 km. That is a property of brute-force ray marching; a GPU mesh with discrete clusters needs the CDLOD morph the terrain README specifies.
- **The atmosphere is the Salt Lake column everywhere** (ground at 1,300 m, AOD 0.082, OPAC continental clean); points below its ground (the oceans) are clamped to it, so the haze over the Pacific is that of a 1,300 m high desert valley. The sphere is fixed at the spot; elsewhere it departs from the ellipsoid (about 100 m at 1,000 km), which is sub-pixel at those distances.
- **Water is flat and one colour.** The ocean glint is there (Cox-Munk, wind 5 m/s), but wind, chlorophyll and the Great Salt Lake's own colour are fixed stand-ins; land below sea level (Death Valley) would flood; Utah Lake is missing.
- **The ground is lidar with no plants**, and it keeps roads and house pads (straight lines and terraces in the landing, S15 gap 6).
- **No night lights, moon or stars.** The night side is black; that matches the Natural Present (no cities) but the moon and stars exist in `celestial` and are not drawn.

## Real time: what would have to be true

Nothing in this video is real time. Every element is a CPU reference evaluated per sample; the 1080p frames take minutes of wall time each on 14 cores. The pieces that make it real time are mostly specced and partly measured, but not yet built into one frame:

| Element here | Real-time path | Status and measured cost |
|---|---|---|
| Terrain primary visibility (CPU ray march) | `terrain` GPU clusters, CDLOD morph, GPU-driven selection, into a deferred G-buffer (S15 gap 7) | terrain already renders the Wasatch on the GPU (S1's path to 2 m: 0 holes, generation p99 0.13 ms), but its forward pass is a debug Lambert with no depth, and CPU selection takes 100 to 700 ms per frame until `terrain-0003` |
| Sky and aerial perspective | `atmosphere` GPU passes plus aerial-perspective froxels (atmosphere-0005) | sky + composite measured 0.056 ms p99 on the RTX 4070 SUPER; froxels not built |
| Clouds | `clouds` GPU march (clouds-0006), S9's footprint-stepped marcher | S9 measured the whole disc and limb at p99 0.19 ms and descent at 0.96 ms (budget 1.5 ms); lighting not fitted, `clouds.shadow` and `clouds.sky` not built |
| Terrain and cloud shadows, sky light | `lighting-gi` horizon pages (unmerged branch) and `clouds.shadow` | horizon pages exist on a branch; estimated 0.10 ms amortized (UNVERIFIED scaling) |
| Water | `ocean` `water.surface` pass (ocean-0005), the Slang module already exists and matches the CPU BRDF to 6.2e-5 | pass not built |
| Surface colour | a materials contract (S15 gap 1) and ecology zones in code (`ecology-0001`), table lookups per pixel | not built; the cost is small (S15: surface materials 1 s of 3,100 CPU s) |
| Observer | `camera-optics` GPU pass | already a render-core pass (milliseconds or less) |

Shortest path to a real-time Dive that looks like this preview: (1) `terrain-0003` GPU selection plus a G-buffer with depth, normal and material id; (2) atmosphere sky and froxel aerial perspective composited over it; (3) S9's marcher promoted into clouds-0006 with S15's lighting as the reference; (4) horizon pages for sun and sky occlusion. Those four are the elements that cost more than 99% of the CPU time here, and each already has a spike or a measured GPU prototype (terrain selection is the one still far over budget). Water, materials and the observer are then cheap. This video is the reference those passes should match, frame for frame, on the same path.

## S16b: below the valley floor, down to the cells (montage)

The owner asked to continue the Dive from S15's hero view down to the microscopic. No single renderer covers 1.7 m to 10 um today, so **S16b is a montage of three standalone renderers joined by cross-dissolves**. Each dissolve is a **montage seam**, not a continuous world: the ground, the plant and the light change across it. The video labels each segment and each seam on screen.

| Time (s, 24 fps) | Camera | Renderer | Real time? |
|---|---|---|---|
| 0 to 2.5 | eye 1.7 m at S15's spot, tilts from S15's pitch +5 deg down to -60 deg (smoothstep) | **A: S16** (this spike, S15's layer composite), CPU | **offline** (117 CPU s per 360p frame at 2 spp, 15 s wall on 8 shared threads; 72 frames, 2.3 CPU hours. At 1080p, 1 spp, 3 sky rays: 638 CPU s per frame, of which terrain primary 221, clouds 180, sky-light occlusion 120) |
| 2.5 to 3.0 | descends along the view ray, 1.96 m to 1.2 m from the ground | **seam 1**: A dissolves into B over 12 frames | |
| 2.5 to 6.0 | 1.96 m to 7 cm, elevation 60 to 35 deg | **B: S10 ground** (`spikes/s10-ground-surface`, `fan` site: Little Cottonwood mouth, the nearest of S10's sites, same bench soils), GPU, S10b fast options `--opt 14334 --bake-q 1.05 --margin 512` | **real-time capable**: S10b measured 6 to 10 ms per 1080p frame standalone on the RTX 4070 SUPER |
| 5.2 to 6.0 | 15 cm to 7 cm | **seam 2**: B dissolves into C over 20 frames | |
| 5.2 to 15.2 | 15 cm to 10 um, ending on one stoma; brightfield microscope look blended in below 100 um | **C: S8b blade** (`spikes/s8b-blade-realism`, S8's hero blade: 3 mm x 32 cm, *Pseudoroegneria spicata* dimensions, default `--opt 11`), GPU | **real-time capable**: S8 measured 7.7 ms p99 standalone on the reference GPU |
| 15.2 to 17.2 | hold on the last frame | C | |

**1080p status:** segments B (S10) and C (S8b) were rendered at 1920 x 1080 on the shared L40S (84 and 241 frames, each segment in under a minute including PNG writes; S10 reported 3.2 ms p50 and S8b 0.4 to 2.3 ms p50 per frame, single repetitions on a GPU shared with other agents, so not timing numbers). Segment A was stopped by the lead after 13 of 72 frames (showcase videos now come from the live engine, `apps/stw`), so no 1080p S16b video exists; all frames are kept under `$STW_DATA/spikes/s16b/hd/` and `$STW_DATA/spikes/s16/b-tilt-hd/`.

All three segments descend at the same rate, 0.417 decades per second, log-uniform in distance, so the dissolves happen at matched scale: the camera distance is the same in both renderers at every frame of a dissolve. **Exposure**: each later segment is multiplied by one constant gain in linear light so its mean luminance equals the previous segment's at the middle of the dissolve (`s16b_montage.py`); nothing else is graded. S10 and S8b get S15's sun elevation (15 deg) through small additive overrides (`S10_SUN`, `S8_SUN`); S10's azimuth is S15's (288 deg, behind the camera's right shoulder, camera looking east at 95 deg); S8b's blade has no geographic frame, so its sun is placed at the same angle relative to the camera (azimuth 44 deg in the blade frame).

The plant: ecology-0003 puts S15's bench in basin big sagebrush steppe, whose native bunchgrass is **bluebunch wheatgrass** (*Pseudoroegneria spicata*), not cheatgrass (introduced, excluded from the Natural Present). S8's blade already follows its dimensions; the tuft around it is S8's procedural bunch.

What is wrong across the seams, and why:

- **Seam 2 is the big one: the grass appears out of nowhere.** S10 is ground only (soil, gravel, cobbles, crust; no plants) and S8b's ground is a flat, smooth brown stand-in under its bunch. So at 15 to 7 cm the image dissolves from bare gravel and biological crust to a grass tuft over a featureless floor. A continuous version needs the plants and the ground in one renderer: S8's blades instanced on S10's surface, with ecology's placement (a bunch at the eye's feet) instead of each spike's own scene.
- **Seam 1 changes the light and the ground.** S16's ground at 2 m is S15's lidar plus the S14 sage material (no rocks, no plants within a few metres of the eye), S10's is a procedural gravel fan with cobbles; S10 has its own sky-light model (`sky_irr` 0.55 of the sun's 3.0), not the atmosphere layer's. The constant gain matches the mean, not the colour.
- **The cobbles' white faces show a blocky texture** in S10 at these options (visible from 2 m to 30 cm): the baked albedo at `--bake-q 1.05`. S10b's own descent (sun at 42 deg) shows it less; the low sun here makes it prominent.
- **The S8b bunch sits on S8's own ground and sun, not Utah's.** The microscope end (transmitted brightfield, decided by the lead, camera-optics open question 1) is a look blended in by S8 below 100 um, not an optical model of a microscope.

Shortest path from this montage to one continuous world below 2 m: the two GPU spikes are already within budget on their own (S10b 6 to 10 ms, S8 7.7 ms p99 at 1080p), but each fills the whole frame budget alone and they never run together. (1) Make S10's ground and S8's blade passes render-core passes drawing into one depth buffer, with ecology choosing the bunch at the eye's feet (bluebunch wheatgrass, from ecology-0003's BpS); (2) blend each between its footprint ranges (S10 fades out below its finest octave, S8's relief takes over below 40 mm) instead of dissolving whole frames; (3) light both from the atmosphere and celestial layers instead of each spike's own sun and sky constants. Segment A is the expensive one (the whole S16 CPU composite at eye height); in an engine the near ground there would be S10 too, so the first seam disappears with the same work.

## Reproduce

```sh
tools/remote spikes/s16-dive-flyin/run.sh path --fps 24 --dur 15.4
tools/remote spikes/s16-dive-flyin/run.sh render --tag preview --w 640 --h 360 --spp 2 --fps 24 --dur 15.4   # CPU, no GPU lock; skips existing frames
tools/remote spikes/s16-dive-flyin/run.sh display --tag preview          # camera-optics on llvmpipe (no GPU)
tools/remote spikes/s16-dive-flyin/run.sh encode preview 24 20           # ffmpeg x264 -> $STW_DATA/spikes/s16/preview.mp4
ssh stw-pod python3 .../spikes/s16-dive-flyin/stats.py /workspace/stw/spikes/s16/preview   # per-band cost table
```

S16b (360p shown; 1080p is the same with `--w 1920 --h 1080` and `--spp 1 --sky-rays 3` for A):

```sh
tools/remote bash -c 'RAYON_NUM_THREADS=8 spikes/s16-dive-flyin/run.sh render --tag b-tilt-prev --path tilt --w 640 --h 360 --spp 2 --fps 24 --dur 3.0 && spikes/s16-dive-flyin/run.sh display --tag b-tilt-prev'
tools/remote bash -c 'spikes/s16-dive-flyin/s16b.sh build'
tools/remote bash -c 'cd spikes/s10-ground-surface && ../../tools/gpu-lock --shared $CARGO_TARGET_DIR/release/s10-ground-surface calib --site fan'   # once per pod
tools/remote bash -c 'D=$STW_DATA/spikes/s16b/prev; spikes/s16-dive-flyin/s16b.sh s10 $D/b --w 640 --h 360 --frames 84 --d0 1.96 --d1 0.0702 --e0 60 --e1 35 --az0 275 --az1 275'
tools/remote bash -c 'D=$STW_DATA/spikes/s16b/prev; S8_SUN=15,44 spikes/s16-dive-flyin/s16b.sh s8 $D/c --w 640 --h 360 --frames 241 --t0 0.16478 --t1 1.0'
python3 spikes/s16-dive-flyin/s16b_montage.py build <a png dir> <b dir> <c dir> <out dir> --labels   # then ffmpeg -framerate 24
```

`s16b.sh` wraps every GPU run in `tools/gpu-lock --shared` with a 290 s timeout inside the lock; S10 and S8b skip frames that already exist. `S16B_SOFTWARE=1` runs both on llvmpipe instead (slow: minutes per 360p frame for S8b).

Needs on the pod (`STW_PUSH_DATA`): `derived/terrain/v1`, `derived/clouds/snapshots/era5-2012-06-25T01.stwc`, `spikes/s12/ftab-v5.bin`, `spikes/s14/material-v1.bin`, `raw/egm2008/geoids/egm2008-2_5.pgm`. Frames land in `$STW_DATA/spikes/s16/<tag>/` (HDR f16 plus a JSON sidecar with pose and per-element CPU seconds, then `png/`).
