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

PLACEHOLDER

## What looks wrong, and why

PLACEHOLDER

## Real time: what would have to be true

PLACEHOLDER

## Reproduce

```sh
tools/remote spikes/s16-dive-flyin/run.sh path --fps 24 --dur 15.4
tools/remote spikes/s16-dive-flyin/run.sh render --tag preview --w 640 --h 360 --spp 2 --fps 24 --dur 15.4   # CPU, no GPU lock; skips existing frames
tools/remote spikes/s16-dive-flyin/run.sh display --tag preview          # camera-optics on llvmpipe (no GPU)
tools/remote spikes/s16-dive-flyin/run.sh encode preview 24 20           # ffmpeg x264 -> $STW_DATA/spikes/s16/preview.mp4
ssh stw-pod python3 .../spikes/s16-dive-flyin/stats.py /workspace/stw/spikes/s16/preview   # per-band cost table
```

Needs on the pod (`STW_PUSH_DATA`): `derived/terrain/v1`, `derived/clouds/snapshots/era5-2012-06-25T01.stwc`, `spikes/s12/ftab-v5.bin`, `spikes/s14/material-v1.bin`, `raw/egm2008/geoids/egm2008-2_5.pgm`. Frames land in `$STW_DATA/spikes/s16/<tag>/` (HDR f16 plus a JSON sidecar with pose and per-element CPU seconds, then `png/`).
