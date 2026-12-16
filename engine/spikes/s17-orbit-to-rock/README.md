# Spike S17: orbit to a rock grain on Twin Peaks (claude-agent-dive2)

Task: [`tasks/spikes/s17-orbit-to-rock.md`](../../tasks/spikes/s17-orbit-to-rock.md). One continuous-looking 1080p video from 10,000 km down to quartz sand grains 1 mm from the camera on the Twin Peaks summit talus, built only from pieces that run in real time (or close to it) on the reference GPU:

1. **Live engine** (`apps/stw`, render-core-0009) on `bench/paths/dive-orbit-to-summit.path.toml`, from orbit to about 2.8 m above the summit ground.
2. **S10b talus ground renderer** (`spikes/s10-ground-surface`, candidate A: `--opt 14334 --bake-q 1.05 --margin 512`) from 2.9 m to 1 mm.
3. A labelled 1 s cross-dissolve at the seam.

Video: `gallery/2026-12-11/790-s17-orbit-to-rock.mp4` (local, gitignored). Stills: 791 (seam, same instant from both renderers), 792 (descent sheet).

## Timeline

| Video time | Source | Camera |
|---|---|---|
| 0 to 42.28 s | live engine, path frames 0 to 4228 at 100 fps (one path step per video frame, real-time speed) | 10,000 km to D 2.8 m (D = height above the terrain under the camera, from the app overlay) |
| 42.28 to 43.28 s | **seam**: linear cross-dissolve, app frames 4228 to 4328 into S10 frames 0 to 100 | D 2.8 to 2.1 m, both sources follow the same height curve |
| 43.28 to 59.80 s | S10b talus | 2.1 m to 1 mm slant distance; ends on a quartz sand grain among soil crumbs |

## How the handoff is matched

Read from the app at the seam (HUD shots `--shots 4078,...,4478`, path UTC 2026-10-01 22:30):

| | App (frame 4278) | S10 (frame 50, same instant) |
|---|---|---|
| View | heading 90 deg (east), pitch -20 deg, 60 deg vertical FOV | same (`--heading 90 --pitch0 -20 --fov 60`) |
| Height above ground | D 2.4 m (overlay; 2.8 m at 4228, 1.7 m at 4378) | h(t) fitted to the overlay: 2.83 m at S10 frame 0, -0.142 decades/s (least squares over frames 4228 to 4378), easing to the path's own decade per 5 s over 3 s |
| Ground | real terrain, rising ahead (1 m lidar) | talus plane rising 34 deg ahead (the S10 site slope), terrain octaves above 2 m dropped (`--terr-max 2`, see below) |
| Sun | celestial: elevation 27.6 deg, azimuth 237.4 deg | `--sun-el 27.6 --sun-az 237.4` |
| Exposure | camera-optics auto exposure, EV100 15.6 | `--match-png`: S10's exposure scalar solved by bisection so its frame 50 has the app frame's median display luma (region x 10 to 90%, y 25 to 95%); then held fixed. 0.92 stops darker than S10's own auto exposure |

After the dissolve the S10 pitch eases from -20 to -30 deg over 9 s; the heading stays east.

## Results

### Seam

Measured by `seam.py` on the encoded sources and the final video (8-bit display values, Rec. 709 luma):

| Same instant (app frame 4278, S10 frame 50) | App | S10 | Step |
|---|---|---|---|
| median luma, matching region | 94.7 | 93.3 | **-1.4 levels** (the match target; the residual is encoding) |
| mean luma, whole frame | 84.9 | 95.0 | +10.1 levels |
| mean linear luminance | 0.096 | 0.136 | **+0.51 stops** |
| mean R/G, B/G | 1.12, 0.82 | 1.09, 0.92 | S10 is bluer (grey and blue-grey siltstone blocks, sky term) |

- Matching medians leaves the means apart: the talus frame has a wider luminance spread (bright tan quartzite blocks, dark shadow gaps) than the engine's uniform 0.3-albedo slope, so its mean is half a stop brighter. Matching the mean instead would darken the median by about the same amount; the median was chosen because it is what the eye takes as "the ground's brightness".
- Without matching, S10's own auto exposure (mean linear luminance to 0.20) would have been 0.92 stops brighter than the matched one, so the seam would have stepped by about 1.4 stops.
- In the final video the frame mean moves from 84.5 to 94.7 levels across the 1 s dissolve. The largest frame-to-frame change inside the dissolve is 0.56 levels (median 0.11), against 0.40 levels maximum in the second of app footage before it and 0.34 after it: the seam is a slow brightening, not a pop.
- What the eye sees at the seam is the content change (smooth beige slope to coloured blocks), not a brightness step. Gallery 791 shows both renderers at the same instant.

### Real-time frame cost (clean timing runs, no video)

Reference machine, RTX 4070 SUPER (driver 580.178.04), 1920x1080, exclusive `tools/gpu-lock` per segment, nvidia-smi every 100 ms. **Desktop in use** (owner session, four monitors), load average 35 to 50 from other agents. Recording runs are not used for timing (their readback and encoding make the numbers invalid: the S10 recording run reported p50 18.8 ms).

**Live engine**, headless (no window, no readback), path frames 0 to 4328, one path frame per rendered frame (it runs faster than real time where it can):

| | frames | frame wall p50 / p99 (ms) | GPU p50 / p99 (ms) | CPU terrain prepare p50 / p99 (ms) |
|---|---|---|---|---|
| whole run | 4,327 | 1.49 / 14.95 (467 frames over 10 ms) | 1.00 / 3.92 | |
| B0 (orbit) | 1,716 | 1.01 / 3.34 | 0.81 / 1.20 | 0.42 / 2.42 |
| B1 | 629 | 1.34 / 3.30 | 1.06 / 1.29 | 0.66 / 2.52 |
| B2 | 467 | 1.48 / 3.56 | 0.63 / 1.08 | 0.82 / 2.76 |
| B3 | 457 | 2.24 / 4.96 | 0.76 / 0.89 | 1.50 / 3.96 |
| B4 (near the ground, to the seam) | 1,058 | **9.08 / 16.95** | 2.49 / 4.12 | **8.06 / 15.39** |

The GPU was at P0 in only 44% of samples (41% at 2,700 MHz or more, median 2,085 MHz): the app is CPU-bound and the GPU idles between frames, so the GPU numbers are upper bounds. Near the ground (B4, 45k clusters) the frame is dominated by CPU terrain preparation on the render thread (bottleneck 2 in the app README); terrain-0003 GPU selection removes it. The GPU part alone fits the 10 ms budget everywhere.

**S10b talus** with the S17 camera (2.9 m to 1 mm, 1,752 frames), GPU time of the ground pass alone (max of 2 timed reps per frame, 3 ms heater before each frame, as S10's `bench.sh`). Every frame at P0 and at least 2,700 MHz (median 2,775 MHz):

| distance | frames | p50 | p99 | max (ms) |
|---|---|---|---|---|
| 1 to 3 m | 273 | 4.97 | 6.09 | 6.38 |
| 0.1 to 1 m | 483 | 5.38 | 7.31 | 9.09 |
| 1 to 10 cm | 496 | 6.12 | 9.70 | 10.39 |
| 1 to 10 mm | 500 | 5.94 | 7.38 | 7.73 |
| **all** | 1,752 | **5.77** | **9.47** | 10.39 |

Real time at 100 Hz in the sense of under 10 ms per frame at p99, but the ground alone uses almost the whole frame budget; its slice is 1.5 ms (same picture as the lead's S10b reference-machine run: talus p99 9.82 ms). No sky, atmosphere or other layer runs in this segment.

## What is not matched (honest list)

- **Content, not only shading.** The engine has no surface materials yet (every surface is terrain's 0.3 albedo grey-beige, smooth 1 m lidar), while S10 draws coloured talus blocks from measured soil and geology. The dissolve hides the cut but the ground visibly changes from a smooth beige slope to a block field. Closing this needs the surface-material contract (app README request 2) and terrain-micro.
- **Geometry.** S10's ground is its site's 34 deg talus plane plus grains, not the lidar summit. The app's real slope ahead is similar (the ground fills the frame up to 10 deg above the horizon), but the 4 to 128 m S10 terrain octaves were dropped, and the small patch of sky at the top left of the app frame becomes ground.
- **Sky and sun colour.** S10 has its own fixed sun and sky irradiance (3.0 : 0.55) and an ACES tone curve; the app uses atmosphere transmittance and camera-optics' sensor response. Exposure is matched on display luma, not derived from physical units.
- **Precision.** S10 evaluates heights in f32 world units. With the site's 4 to 128 m terrain octaves (amplitudes of metres) the heights lose about 1 um, which draws stripes and grids at 1 cm to 1 mm (visible in gallery 730 too). `--terr-max 2` keeps heights small; the fix for production is camera-relative height evaluation (terrain-micro).
- **Target.** The S10 descent normally ends on the highest point in a 2 cm square, which is always a rock face (featureless below the 2.5 mm speckle). S17 picks the highest point whose top grain is sand (`--target-kind sand`), so the last frames show 0.1 to 0.75 mm quartz grains and soil crumbs.
- The app segment is the lead's 1080p100 recording `out/stw/dive-orbit-to-summit-clean.mp4` (gallery 770, made from the same binary and path file at commit 9b6df53, unchanged since), re-used rather than re-recorded. Its exposure history is continuous; the HUD shots used for matching hold one frame for 40 to 60 frames instead.

## Reproduce

From the repo root. Data: terrain pages under `$STW_DATA/derived/terrain/v1`; S10 needs `out/s10/calib_talus.json` (rerun `calib`, 7 s).

```sh
# 0. builds
CARGO_BUILD_JOBS=4 nice -n 19 cargo build --release -p stw-app
(cd spikes/s10-ground-surface && CARGO_TARGET_DIR=/data/stw/s17/target CARGO_BUILD_JOBS=4 nice -n 19 cargo build --release)
B=/data/stw/s17/target/release/s10-ground-surface
(cd spikes/s10-ground-surface && nice -n 19 ../../tools/gpu-lock --shared $B calib --site talus)

# 1. live engine segment (1080p, 100 fps, no overlay; readback, so no timings)
nice -n 19 tools/gpu-lock --shared target/release/stw --headless --no-hud --size 1920x1080 --record-fps 100 \
  --record out/stw/dive-orbit-to-summit-clean.mp4 --path bench/paths/dive-orbit-to-summit.path.toml
# handoff values: HUD stills (D, sun, EV100) and the seam frame for exposure matching
nice -n 19 tools/gpu-lock --shared target/release/stw --headless --path bench/paths/dive-orbit-to-summit.path.toml \
  --shots 4078,4178,4228,4278,4328,4378,4478 --warm 40 --shots-dir /data/stw/s17/shots/hud
ffmpeg -i out/stw/dive-orbit-to-summit-clean.mp4 -vf "select=eq(n\,4278)" -vframes 1 /data/stw/s17/seam/app-4278.png

# 2. S10b talus segment, matched (writes out/s10/descent_talus_s17rec.mp4)
cd spikes/s10-ground-surface
nice -n 19 ../../tools/gpu-lock --shared $B descent --site talus --tag s17rec --reps 1 --warm 1 --heat 0 \
  --video --fps 100 --crf 14 --match-png /data/stw/s17/seam/app-4278.png --match-frame 50 \
  --s17 --fov 60 --sun-el 27.6 --sun-az 237.4 --heading 90 --pitch0 -20 --pitch1 -30 --h0 2.83 --rate0 0.142 \
  --rate1 0.2 --ramp 3 --terr-max 2 --target-kind sand --opt 14334 --bake-q 1.05 --margin 512
cd ../..

# 3. dissolve, labels, 2-pass x264 at 6 Mbit/s; seam measurement
spikes/s17-orbit-to-rock/compose.sh out/stw/dive-orbit-to-summit-clean.mp4 out/s10/descent_talus_s17rec.mp4 out/s17/s17-orbit-to-rock.mp4 6000
/data/stw/.venv/bin/python -I spikes/s17-orbit-to-rock/seam.py out/stw/dive-orbit-to-summit-clean.mp4 \
  out/s10/descent_talus_s17rec.mp4 out/s17/s17-orbit-to-rock.mp4

# 4. clean timing runs (exclusive lock, about 1 minute each), then the tables above
STW_BIN=target/release/stw spikes/s17-orbit-to-rock/timing.sh both s17time
python3 -I spikes/s17-orbit-to-rock/timing_summary.py s17time
```

S10 options added for S17 (all default to the old behaviour): `--fov`, `--sun-el`, `--sun-az`, `--terr-max`, `--target-kind`, and in `descent`: `--s17` (camera schedule above, `--h0 --rate0 --rate1 --ramp --heading --pitch0 --pitch1`), `--fps`, `--crf`, `--expo`, `--match-png`, `--match-frame`.

## Next

1. Put S10b into the app's `terrain_micro.raster` slot instead of cutting between programs: one frame graph, one exposure, one sky (needs the terrain-micro contract and the camera-relative height fix).
2. Surface materials in the app (soil and geology colours) so the beige-to-talus content jump disappears.
3. Ground cost 5.8 ms p50 / 9.5 ms p99 against a 1.5 ms slice (S10b's levers: per-texel sun visibility, composite table, bounded fallback).
