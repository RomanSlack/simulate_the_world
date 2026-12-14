# Regional storm and orbital descent, 2026-12-13

[ADR 0069](../decisions/0069-shower-columns.md) and [ADR 0070](../decisions/0070-regional-front.md) are proposals. The regional sounding is a controlled experiment embedded in June ERA5 weather. It is not a hindcast for the autumn walking scene.

## What to look for

The [Draper Ridge virga photo from KSL](https://www.ksl.com/article/46564211/pics-of-the-month-who-knew-utah-could-be-so-green) shows separate soft shafts, visible distant terrain through the gaps, and an uneven shelf. For orbit, compare the June 25 2012 Terra MODIS true-colour crops for the western US and Pacific under $STW_DATA/refs/clouds/orbit. Real cloud fields there show coherent streaks across multiple sizes. Dense groups of equal-sized spots are a remaining problem.

The [west baseline](../../gallery/2026-12-13/storm-140.jpg) had local drops in blue sky. The [wet start](../../gallery/2026-12-13/storm-161.jpg) advances the storm 900 seconds while leaving solar time fixed. The far shaft follows middle-layer coverage, interpolating toward the lower wind as the drop falls. Terrain shadows use the same source. Local mist has a shorter effective path in this mode. Nearby particles still follow the prescribed rate, without a resolved per-drop humidity budget.

Measure horizontal separation at the ridge in the 1600 by 900 west image, rows [422,576), columns [500,1400). Mean row standard deviation of 8-bit PIL L was 2.29 in 140, 12.22 in 154, 11.93 in 161 and 4.95 in 166. Contrast alone is not realism. This crop catches the washed-out valley when sun ray count is cut too far.

## L40S tests

All captures use live apps/stw. No video. View the orbit-* images in the [daily gallery](../../gallery/2026-12-13/index.md). The 1280 by 720 orbital stills hold sunlight fixed at 21 UTC on the Olympus path. Frames 100, 600, 900, 1030, 1100, 1200, 1300, 1500 and 1800 each warm 20 frames. Set 150 is the initial calibrated T21 baseline, 151 bounds refinement and corrects phase, 152 disables cloud rendering to isolate the faint rings over Canada. Set 153 changes sample spacing and the sun march. Set 157 tried a 500 m independent-column transition, rejected. Set 160 switches to the regional sounding over T18. Set 165 uses T21 to isolate ice shear. These sparse checks cannot certify continuous motion.

West walk, 1920 by 1080, 13 s, no recording. Times in ms, captured under the exclusive GPU lock. The baseline and wet start contain different amounts of cloud in view.

| Run | Variant | Mean FPS | Frame p99 | GPU p99 | Clouds p50 | Clouds p99 |
|---|---|---:|---:|---:|---:|---:|
| 128 | Initial west | 60.17 | 20.00 | 13.05 | 6.20 | 8.38 |
| 158 | Wet shelf | 47.28 | 26.00 | 17.86 | 10.45 | 13.24 |
| 164 | Regional background | 46.49 | 26.00 | 18.84 | 11.31 | 14.13 |
| 169 | Four sun samples and 56 primary steps | 58.66 | 21.99 | 25.37 | 6.63 | 11.09 |
| 174 | Regional share, skip empty layers and combine short rain samples | 52.81 | 23.99 | 16.03 | 8.37 | 11.22 |
| 179 | Anchor bend to sounding latitude | 51.23 | 23.00 | 15.80 | 8.65 | 11.09 |
| 184 | Integrated upper ice profile | 52.17 | 23.00 | 15.83 | 8.66 | 11.05 |
| 189 | Adapt near intervals below the source deck | 60.67 | 20.00 | 23.25 | 5.57 | 11.30 |

The 1080p daylight orbit traversal 159 logged 155.19 FPS and 11.76 ms GPU p99, with variable clocks down to 2295 MHz in the last 70 samples. Diagnostic only. No reference desktop Dive result.

## Separating exposure and sampling

For 185 and 190 use the regional snapshot with the same solar time. In 190 set manual exposure rather than the orbit meter. Capture individual stills in apps/stw using this pod command from an existing release build.

```sh
STW_CLOUDS_SETTINGS=thick=1,clip=0,sun=3,far=56,vbase=0.38,diffk=0.18 STW_SHADOW=slices=4 \
tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" --path olympus-orbit \
  --clouds --clouds-profile valley-view --clouds-snapshot wasatch-east --materials analytic \
  --target-px 2.5 --taa on --aod 0.05 --response dorf --look cinematic --wb d65 \
  --exif 8,0.001,100 --no-vignetting --utc 2012-06-25T21:00 --headless --no-hud \
  --size 1280x720 --warm 20 --shots 900,901,1030,1031,1100,1101,1200,1201,1300,1301,1500,1501,1800,1801 \
  --shots-dir out/stars/190
```

At 1100 the meter shifted from EV 15.9 to 16.1 over the two 20-frame warmups. Luma residual was 8.125 levels at auto exposure and 1.061 fixed. These are separately settled views, so they cannot measure an in-flight exposure jump. For 190 use backward Farneback at 320 by 180, crop eight pixels and subtract the warped first view. At 900, 1030, 1100, 1200, 1300, 1500 and 1800 the mean absolute differences were .701, .974, 1.061, .756, .578, .798 and 1.028 levels. At most .008% of pixels exceeded 25 levels. Recheck the uniform-looking storm edge, the softer than expected upper ice and the near-ground shadow timing under flight.

Repeat 191 held 2520 MHz for the final 70 samples. West walk mean 63.08 FPS, frame p99 20.00 ms, GPU p99 12.47 ms, cloud p50/p99 5.50/7.84 ms. Keep both runs. Regional flight 192 used frames 50 through 2048 at step 2 with automatic exposure. It logged 138.58 FPS and frame p99 18.62 ms at variable clocks, down to 2265 MHz in the last 70 samples. This is a diagnostic, not a gate result.

### 2026-12-13, travelling shelf and observer rain

In the Wasatch Terra comparison, the simulated band over the lake had an unusually straight edge. Run 311 cut a conspicuous notch into it. Run 316 retains the local sounding within 10 km along the shelf and gradually introduces a wind-advected 26 km mode on the flanks. Run 325 skips noise only outside conservative bounds for both folds, the intermediate bend and the layer tilt.

At 1280 by 720, blur luma by 8 px. For columns 200 through 1079, take the last row above 175 in the first 560 rows. Smooth that line by 32 px and measure standard deviation after linear detrending. At poses 1200 and 1300 this gives 8.79 and 11.59 px for 193, 13.45 and 22.94 for 311, 12.33 and 21.50 for both 316 and 325. Bright area at 1200 moves from 55.17% to 54.30%. Seven adjacent pairs have worst motion-compensated mean residual 1.061 to 1.066 levels. These are shape and continuity checks, not a cloud accuracy score. The top still has repeated round openings.

In 319 to 324, compare wet-start observers after 900 s at latitude 40.676. At longitude -112.10 the new observer is dry and distant shafts remain visible. Mean absolute luma change is 22.09 levels there, 0.31 at -111.842 and 2.49 at -111.91. The gate controls the local observer, not a persistent map of soil moisture. ADR 0077 is proposed.
