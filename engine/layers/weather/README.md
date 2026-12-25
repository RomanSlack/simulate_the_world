# Weather

Airborne snow is an opt-in apps/stw prototype under proposed
[ADR 0054](../../docs/decisions/0054-airborne-snow.md). No new crate
or assigned reference-machine budget. [Study](../../docs/research/airborne-snow.md).

The near field spans walking and treetop views. The atmosphere and cloud layers supply the larger scales.

## Inputs

STW_SNOWFALL=3,-5,1,.45,aggregate supplies solid precipitation in
mm liquid equivalent per hour, Celsius, east and north velocity in m/s,
and optional auto, powder, aggregate, wet or graupel. World seconds drive
motion. A separate snow event can supply the same Weather fields.

## Outputs

The weather.snowfall pass composites depth-tested airborne flakes and
extinction in HDR after TAA and before camera optics. It never deposits
mass. Three periodic 6, 18 and 54 m ECEF cubes bound the local work.

### Proposed: one function for snow or rain (hold-storm, 2026-12-25, not built)

Today two functions named `snow_share` decide it: `day.rs` for what falls (date, latitude,
height; half snow at 0.75 C) and `snow-ice/src/storm.rs` for what reaches the ground (the
event's temperature; half at 0.5 C). At one temperature the lines lie 38 to 39 m apart in every
month and the shares differ by up to 0.23. An event's own temperature moves them much further:
thaw.json, valley.json and gust.json snow in June at every height from 1,280 to 3,600 m, where
`day.rs` rains (all computed with a port of both functions). `tests/storm_contract.rs` compares
them (written, not run yet, ignored until this is built). Weather would publish:

```rust
/// Air temperature at a place and height, C. Inside an event: the event's own, carried from
/// its height with the lapse rate, blended by the event's weight. Elsewhere: the storm of that date.
pub fn air_c(unix_s: f64, lat_deg: f64, altitude_m: f64, event: Option<EventAir>) -> f64;
pub struct EventAir { pub temp_c: f64, pub altitude_m: f64, pub weight: f64 }
/// Share of the water that falls as snow.
pub fn snow_share(temp_c: f64, humidity: f64, pressure_pa: f64) -> f64;
```

`snow-ice`, the falling flakes, the shafts and the wet ground would all call the second with the first.

- **Can both temperatures come from one source?** Not yet. `day.rs` has a climate mean by
  date and height. An event file has one temperature by hour and does not say for which height
  (thaw.json snows at -8 C on 25 June). The files need one new field, the height of their
  temperature. Then `air_c` can be the one source.
- **The threshold is open, and weather decides.** Two measurements differ. Half snow at 2.0 C
  at Salt Lake City airport (hourly reports, `constants-air.md` row 3, 411eb98b6). Half at
  1.0 C as the mean of 6,883 stations, 0.7 C at 90 to 100% humidity and 2.2 C at 70 to 80%,
  1.3 C at 80 to 90 kPa and 1.7 C at 70 to 80 kPa (`constants-snow-water.md` row 5, bed3ffd18).
  The first is one dry, high, continental valley, the second a mean over many climates: in
  dry or thin air a flake cools by evaporation and stays frozen in warmer air. That is why the
  proposed function takes humidity and pressure. The airport is still above the value for its
  pressure alone.
  A recount of 206,103 airport reports gives 51% snow at 2.0 C and 87% at 1.0 C (check-sources-2,
  2026-12-25). It holds for the valley. For the peaks there is no measurement.
- **The storm's temperature is open too.** 6 C under the monthly mean in every storm is 3 to
  8 C too cold at the airport from November to February (`constants-air.md` row 2).

## Measurements and log

2026-12-13. Live 7.2 s walk at Lake Blanche, 1920x1080, L40S, exclusive
GPU lock, P0 median 2520 MHz with 100 ms clock samples. Winter ground
with and without a 3 mm/h aggregate storm, before streamer and cloud
changes. No recording. Frame intervals exclude the first timestamp.

| Measure | Without airborne | Aggregate |
| --- | ---: | ---: |
| Wall intervals | 611 | 591 |
| Wall fps | 84.97 | 82.17 |
| Wall p99 ms | 17.999 | 14.003 |
| GPU p99 ms | 7.6243 | 7.6805 |
| Snow pass p99 ms | absent | 0.0493 |
| Intervals above 33.33 ms | 0 | 0 |

Single short pairs cannot establish changes in wall tail latency.
Reference Dive gate untested. Live captures are in gallery/live/snowfall-*.

The dry control includes one busy 210 MHz sample on startup. Treat it
as exploratory. The aggregate run had no such active-clock drop. A
second walk (05) added overcast and 8 mm/h powder with 11 m/s east,
3 m/s north. Across 569 intervals it showed 79.06 fps, 16.316 ms wall
p99, 10.8198 ms GPU p99, 0.0546 ms pass p99 and zero intervals over
33.33 ms. Three active samples ran at 210 MHz during startup. That
run exceeds 10 ms GPU p99 and needs a repeat with sustained clocks.
It does not isolate the cost of the cloud layer from the snow changes.

### 2026-12-13. Valley cycle and blowing snow

Prototype under [ADR 0057](../../docs/decisions/0057-weather-cycle.md).
Start at --utc 2012-06-25T17:00 --clock-rate 1 --snow --clouds
--clouds-profile valley-view. Use STW_SNOW_EVENT=layers/weather/valley.json,
--path layers/weather/valley.path.toml and --clouds-snapshot winter-overcast
for the 21 s valley study. The prescribed 42 h event advances independently
of the sun. This is a synthetic weather study over the June background.

With gust.json, use --clouds-snapshot winter-broken and either ridge.path.toml
or layers/snow-ice/tools/walkway.path.toml. The camera starts after eight
storm hours. Precipitation is zero for the entire shot. A 15 m/s gust tests
wind transport separately from fresh snowfall. Nearby tree contacts are
available with --trees. These runs use --step 4 --record-fps 25.

Three 11 by 11 windows of terrain cells provide wind exposure. Cell keys
seed moving snow. Current column depth, age, liquid content and temperature
gate surface pickup. Tree radius estimates a source height for the nearest
16 contacts. Each active source draws up to 24 soft parcels. These are
visual proxies. The snowpack handles canopy release and melt separately.
There is no conservative transfer between terrain cells or branch-resolved
wind. The terrain windows end at cube face boundaries. A local dry patch
inside a snowy forecast column can still emit snow. Lake rejection uses
the loaded lake region. Rain and flakes share one interpolated population.

During dynamic cover, the ground beam uses the current mean cloud column.
The static atlas updates in slices and leaves old storm shadows after a
fast clearing. The column approximation loses local shadow structure.
The deck follows the camera's event weight and direct density disables the
static cache. Use the ordinary snapshot for static weather benchmarks.

Grove-23 (summit) and 24 (forest) add the metre-scale window and stronger
windward lift. For the locked 25 fps view, downsample to 480 by 270 luma
and compare absolute frame differences in x 45 to 435, y 125 to 235.
Average differences in the 4 to 8 s gust were 1.266 summit and 1.040
forest versus 0.176 and 0.149 in the calm 0.5 to 1.5 s interval. The
coarser trial scored 0.554 and 0.747 during the gust. These are motion
checks on the encoded video. They cannot establish physical accuracy.

Grove-25 measured the four-window version at 1920 by 1080 on the L40S,
exclusive lock, owner desktop unused. After 61 frames the ridge and forest
averaged 98.18 and 128.09 fps. Whole-frame GPU p99 was 11.664 and 8.961 ms.
The airborne draw alone measured 0.101 and 0.112 ms p99 over the full runs.
The particle draw timing excludes CPU source queries. Both runs had two
startup stalls while clocks rose from 210 MHz. No warmed frame exceeded
33.33 ms. The reference-machine 10 ms gate remains open.

### Valley before the storm, 2026-12-13

Run `layers/weather/front/play --size 1920x1080` from a release build
under the GPU lock. Set STW_BIN to override the player. The launcher
defaults to the local v4 terrain. The L40S runs explicitly used v4n.
Use `--headless --input-script layers/weather/front/turn.txt --pace 30`
to repeat the live controller turn. For native capture also pass
`--record-width 1920 --record-fps 30 --record <new-file.mp4>`.

The 1.7 m view at 40.676 N, 111.84182 W looks toward the Wasatch at
17:19 MST on February 1. The measured 20130201T1500 snow field is
supplemented by a synthetic event. The prior snowfall has stopped.
The wind is about 12.7 m/s toward the west-northwest. Local snow
drifts independently of the incoming cloud. The [front study](../../docs/decisions/0058-winter-front.md)
describes the beam approximation and the limits of long walks.

Click to capture the mouse. WASD moves, Ctrl walks, Shift sprints,
Space jumps and F toggles flight. Esc releases the mouse, then exits.

The 3 px terrain target reduces opening panel artifacts compared with
2.25 px. A dark panel still shows at 3.9 s in grove-77. The 16 s
turn (grove-78, timing run 79) at 1920 by 1080 on L40S averaged
74.49 fps after 61 frames. Wall p99 was 16.999 ms and GPU p99
9.554 ms. No frames above 33.33 ms. Not a reference Dive pass.

### Desktop controls, 2026-12-13

From a release checkout, run `STW_BIN=/path/to/stw tools/wasatch-launcher`
on Linux with GTK 3, Python GI bindings and FFmpeg. The installed desktop
entry and the owner's gallery/live/walk-wasatch.sh use the tested binary.
The launcher acquires the shared GPU lock. Additional command line flags
in the gallery wrapper still go directly to the player. STW_PREVIEW can
name a local gallery frame for the launcher header only.

Window size, lens and recording rate persist in the XDG state directory
under stw, alongside session logs. Rendering stays at 1920 by 1080.
Recording reads the game window at its current size. F9 starts or ends
a clip. Resizing closes it. A clean exit also closes the clip. Open clips
uses the desktop Videos directory under Simulate the World, with a new
folder per recorded session. H toggles the HUD, F switches between walking
and flying. Esc releases the mouse. Closing the launcher during a live
walk minimizes it. Stop world asks the player to finish before exiting.

The launcher uses a private stdin pipe for record, hud, view and quit.
A player started this way hides the window through synchronous startup.
The first returned presentation marks readiness. Closing a clip waits for
the encoder. Six queued raw frames bound encoder memory, so a slow encoder
can drop frames. This does not shorten initialization or guarantee 60 fps.

### Winter walking replay, 2026-12-13

Use the Wasatch launcher settings to select Valley sunset or Grass close-up.
The latter starts 15 m west, six minutes earlier, pitched down with a
clearer atmosphere. Both remain walkable. Airborne snow shares the veil's
three world-space gust modes. Short hopping grains travel more slowly
than lifted powder. Canopy release stays separate. This is visual
transport with approximate local slope, without mass routing or collisions
against downstream obstacles. See ADR 0059.

From the repository root with STW_BIN pointing to a release build, run
each capture in a fresh output directory. Both checks require Python OpenCV.

```sh
mkdir -p out/contact
STW_FRONT_VIEW=contact STW_RECORD_CRF=15 tools/gpu-lock --shared layers/weather/front/play --headless --size 1920x1080 --record-width 1920 --record-fps 30 --pace 30 --input-script layers/weather/front/walk.txt --stats out/contact/walk.jsonl --record out/contact/walk.mp4
python3 layers/weather/front/check.py out/contact/walk.mp4 --stats out/contact/walk.jsonl
STW_FRONT_VIEW=valley STW_RECORD_CRF=12 tools/gpu-lock --shared layers/weather/front/play --headless --size 1920x1080 --record-width 1920 --record-fps 30 --pace 30 --input-script layers/weather/front/ridge.txt --record out/contact/ridge.mp4
python3 layers/weather/front/check_ridge.py out/contact/ridge.mp4
```

The panel check counts thick dark patches in a fixed snow band. The ridge
check counts grayscale changes greater than eight in a 700 by 75 pixel
patch after the first second. Both are shot-specific regression checks.

### Winter observer benchmark, 2026-12-13

Hold C on foot to approach the snow. Release to stand. Select Low backlight
and Tele 32° for the backlit drifting grains. Auto depth uses the local
ground plane, with limitations described in ADR 0060. The All sharp option
keeps the same scene and disables lens defocus. Windborne powder uses a
broader angular scattering profile than the low grains.

For the 30 s valley inspection use tuft.txt. For bare ground use observer.txt
instead. Use a separate output folder for each run. The 9 s backlight.txt
path needs STW_FRONT_VIEW=backlight and STW_FRONT_FOV=32 and is for visual
review only. The camera output is an evaluation view with the balanced
look applied. Reference images remain outside the engine.

```sh
mkdir -p out/observer
STW_FOCUS=1 STW_RECORD_CRF=17 tools/gpu-lock --shared layers/weather/front/play --headless --size 1920x1080 --record-width 1920 --record-fps 30 --pace 30 --input-script layers/weather/front/tuft.txt --stats out/observer/stats.jsonl --record out/observer/forest.mp4
python3 layers/weather/front/check_observer.py out/observer
```

The checker expects OpenCV and NumPy. It fails on incomplete cadence,
50 ms stalls, incorrect observer height or terrain overflow. During the
hold at 14 s it measures high-pass contrast of the 24-frame mean and RMS
frame changes in three 640 by 200 crops. These proxies include motion,
compression and lighting. Compare identical paths and encoding settings.

### 2026-12-13, windblown grains (weather-0005)

At 6 to 21 m from the source, individual grains fade into the existing
aggregate transport. Camera distance controls density through opacity,
leaving the integer lane identities stable. Each nearby source has 384
lanes before visibility rejection. The outer grids keep 24 samples per
source. Large packets crossing the camera fade between 16 and 5 m.

Use `front/backlight.txt` at 32 degrees with the backlight preset and
`front/drift.txt` at 51 degrees for the low moving check. Run
`python3 layers/weather/front/check_drift.py path/to/forest.mp4` on the
nine second 1080p30 backlight recording. The connected components measure
transient bright regions, including codec and exposure changes. They are
neither a physical grain count nor a realism score.

Exclusive L40S 1080p tuft walk, warm samples after 61 frames, per-pass
profiling enabled. Baseline 107 vs 124, 76.52 vs 77.06 fps, GPU p99
9.274 vs 9.277 ms, weather.snowfall p99 0.0312 vs 0.0492 ms. This
is a scene measurement only. The reference Dive gate is untested.

Use `--contact` on the 14 second 51 degree drift walk to count large
dark regions in the lower quarter. Compare 110 with 121, which delays W
until 4.65 s to approximate the prior approach after restoring crawl speed.
This is sensitive to dark vegetation. Dim steps remain visible at 5.5 s.

## Valley rain

The autumn walking start uses October 10, 2013 at 23:00 UTC for light and seasonal albedo, with a synthetic 6 mm/h shower and wind east -2, north 1 m/s. This is an interactive weather override. The sky still uses the Wasatch snapshot. Liquid fall speed uses the diameter relation in [Atlas et al., reproduced in Eq. 2](https://amt.copernicus.org/articles/15/503/2022/). The sampled size distribution and brightness are visual approximations. Drops taper at visible depth boundaries.

Live rain attenuates the ground beam and drives a scene-wide wetness state with 3 s wetting and 38 s drying time constants. These are preview times, not hydrological predictions. Soil darkening, sky reflection and impact slope perturbations follow local slope, procedural hollows, exposure and grain height. Blades receive less darkening. Snow is excluded and active runoff retains its own material. The film is optical, adds no stored water volume and has no individual drop collision history. Existing storm and runoff inputs remain separate.

In the crouch replay a 340 by 224 bare-soil crop at (824,668) over 30 frames starting at 4 s gave mean absolute horizontal neighbour differences of 1.258 before and 1.864 after adding the two grain bands. Mean absolute frame differences rose from 0.084 to 0.132. These are 8-bit decoded video values including compression, rain and camera effects. They measure contrast and change, not realism. See gallery runs 41 and 43.

Locked L40S, headless 1920x1080, 68 degree vertical FOV, seven-second rain-walk.txt without recording. The pod did not drive a desktop. Before the extra grains (42) mean 69.06 FPS, wall p99 18.00 ms, GPU p99 11.17 ms. After (45) mean 73.41 FPS, wall p99 16.95 ms, GPU p99 11.25 ms. P0, 68 of the last 70 samples at 2520 MHz, two at 2505. Single runs do not establish a speedup. GPU p99 still exceeds 10 ms. Neither the reference desktop nor The Dive was measured. Use rain-clear.txt to reproduce the two live weather transitions.

### Field gravel and wet impacts, 2026-12-13

The Valley rain start uses a grassland study mix for the whole session. The material resolve keeps the underlying displaced normal and samples the wet pattern and fine grains at the same ray hit. The new short recoil lasts up to 150 ms in a fixed decimetre cell. It complements the longer pool ripples. `rain-gravel.txt` shows this at a 51 degree FOV. These are procedural estimates, pending mapped soil distributions. Reopening in a different start can change the soil at the same location.

Same seven-second walking benchmark on the L40S without recording or pose logging, run 45 to 53. Terrain micro p99 fell from 3.587 to 1.031 ms. GPU p99 fell from 11.255 to 9.010 ms. Mean frame rate rose from 73.41 to 81.27 FPS and wall p99 fell from 16.95 to 15.07 ms. P0, 67 of the final 70 readings at 2520 MHz and three at 2505. The full frame remains over the 10 ms gate. Not a reference-machine Dive result.

On the original crouch crop, run 43 to 50, neighbour differences rose from 1.864 to 3.272 and temporal differences from 0.132 to 0.199. This improves grain separation but also increases temporal variation. Fine rain response is subtle and some grass shadows still look striped.

### 2026-12-13, walking camera in showers

[Field study](../../docs/research/valley-rain-camera.md) compares the west Wasatch foothills against the valley rain walk. Through the ridge crop, varying the integrated shower increased the P90 to P10 span from 23.9 to 27.1 at unchanged exposure. The phase runs independently of gusts near the observer. In a CPU check of 45 phase and path combinations against 8192 midpoint samples per ray the largest absolute difference was below 1e-6.

### West overlook

Select **Launch settings > Start > West overlook** or use `STW_FRONT_VIEW=west`. The 1.7 m eye at 40.696 N, 111.7825 W starts facing southwest. For a repeatable 13 second walk use `layers/weather/front/rain-west.txt` and FOV 51. The route follows the downhill shoulder, crosses west and turns back toward the Oquirrhs. The afternoon trial was strongly backlit. The chosen start uses 17:45 UTC and AOD .035. Keep the old low view as **Valley rain**.

Cloud history now consumes reset once per frame even with temporal AA disabled. Compare the sky irradiance in the matched wind studies in [the diagnostic log](../../docs/research/valley-rain-camera.md).

### 2026-12-13, shared surface wind (weather-0006, review)

Set `STW_WIND=east,north` in m/s, positive toward east and north. Use `0,0` for calm. Otherwise the event or standalone precipitation supplies the surface wind. The rain walk previously moved drops toward (-2,1) while the fallback grass leaned dynamically toward (0.6,-0.8), a 153.43 degree disagreement. The new response kept both component signs in 4096 samples at 32 Hz. Maximum angular deviations from the mean were 9.43, 8.95 and 6.90 degrees for grass, shrubs and trees. These are equation checks. Cloud-layer winds and lake spectra remain separate. See [proposed ADR 0074](../../docs/decisions/0074-surface-wind.md).

### 2026-12-13, dry soil and litter (weather-0008, review)

The terrain source windows also transport fines and short-lived fragments on exposed field soil. Windward slopes lift more material. Dry launches follow the grade across the wind as well as along it. A bounded periodic displacement accelerates flights during the same gust that bends the plants. Fragments tumble through a changing projected width. Nearby individual grains fade to the existing distant plumes. No active precipitation means the fullscreen precipitation veil is skipped.

The dry source requires the field-soil recipe, no local snowpack and low surface moisture. Precipitation of 0.1 mm/h or more or wetness of 0.25 closes it. Lake masks and steep slopes reduce the available area. These are visual thresholds. Ground type and wetness use the current scene and local weather. There is no per-cell soil inventory, debris collision or persistent deposition yet. Under vegetation the effect is subtle.

Compare [calm](../../gallery/2026-12-13/storm-207.jpg), [forward](../../gallery/2026-12-13/storm-208.jpg), [reverse](../../gallery/2026-12-13/storm-209.jpg) and [rain](../../gallery/2026-12-13/storm-210.jpg). The bare-slope diagnostic hides vegetation. Against [211](../../gallery/2026-12-13/storm-211.jpg), the number of pixels changing by more than five luma levels increased from 977 in [212](../../gallery/2026-12-13/storm-212.jpg) to 4860 in [217](../../gallery/2026-12-13/storm-217.jpg) at 1600 by 900. This measures visibility, not physical accuracy. [219](../../gallery/2026-12-13/storm-219.jpg) checks snow. [220](../../gallery/2026-12-13/storm-220.jpg) and [221](../../gallery/2026-12-13/storm-221.jpg) check Lake Blanche crowns.

The rolling cache stores terrain height and normal for 484 addresses per player. A one-cell step on one axis across all four grids retains 440 of 484 samples. Source strength, water exclusion, wind, slope exposure and particle positions are evaluated afresh. After caching, 83 tests passed across stw-app, grass, shrubs, snow-ice, trees-broadleaf and trees-conifer-stand. One coverage print diagnostic was ignored.

| West walk, L40S 1080p | Mean FPS | Median engine CPU ms | GPU p99 ms | weather.snowfall p99 ms |
|---|---:|---:|---:|---:|
| Calm 223 | 79.90 | 2.846 | 10.269 | 0.0002 |
| Dry 13,4 before 224 | 68.68 | 4.029 | 10.482 | 0.0723 |
| Dry 13,4 after 227 | 81.87 | 2.312 | 10.333 | 0.0708 |
| Rain before 225 | 59.91 | 3.091 | 12.635 | 0.0625 |
| Rain after 228 | 60.38 | 3.029 | 12.651 | 0.0627 |

One 13 s walk each. GPU at P0 and 2520 MHz for the last 70 samples of each run. CPU recording also varied, so the entire FPS change cannot be attributed to the cache. Wet GPU p99 rose by 0.016 ms. No desktop Dive gate.

### 2026-12-13, terrain wind (weather-0009, review)

[ADR 0075](../../docs/decisions/0075-terrain-wind.md) defines the two projection rows and 64 speed samples. The weather layer publishes `shaders/shelter.slang` for the GPU consumers. Set WIND_GRID to that uniform before including the shader. Feed `wind_fraction` a camera-relative ECEF point in metres. The result tapers to 1 between 1.5 and 2.5 cells from the camera.

The CPU samples upwind terrain at 1, 2 and 3.9 grid intervals on S2 level 19, using a rolling 16 by 16 height cache. Maximum upwind grade controls the speed fraction, with provisional endpoints of 1 at 2.5% grade and 0.28 at 42.5%. This estimates local shelter. It does not resolve airflow separation, downhill jets or tree wakes. Particle launch strength changes locally. Existing airborne trajectories keep their original phase and direction.

At the lower field the centre fraction was 1.0000 in [233](../../gallery/2026-12-13/storm-233.jpg) and 0.9607 in [234](../../gallery/2026-12-13/storm-234.jpg). On the steep slope it was 1.0000 in [235](../../gallery/2026-12-13/storm-235.jpg) and 0.5049 in [236](../../gallery/2026-12-13/storm-236.jpg). These numbers measure the model, not real wind speeds. The synthetic test moves the grid by one cell and checks three stationary roots with a 0.001 tolerance. The terrain lookup fades out near cube seams.

The release walk with shrub shading and canopy snow release ([237](../../gallery/2026-12-13/storm-237.jpg)) reached 72.73 FPS dry and 60.00 FPS wet in runs 238 and 239. GPU p99 was 10.630 and 12.604 ms. Repeating the dry walk with and without extra grid reuse produced 73.08 and 71.92 FPS for the control vs 73.44 and 72.62 for the candidate. Rejected the extra cache because the difference is within run variation. The original rolling height cache stays. L40S at 1080p, last 100 clock samples at 2520 MHz. No reference desktop Dive gate.

### 2026-12-13, spatial crown gusts (0010)

[ADR 0076](../../docs/decisions/0076-crown-gusts.md) uses the grass wave frequencies and signed wind integral at the tree root, with lag and gain for a 1.15 s crown response. The mean response still handles veering. The reduced phase is relative to the camera, including when the ENU placement origin changes. The placement and sun passes have no independent clocks.

At Lake Blanche, in x >= 520 and y < 510 of the 1600 by 900 standing frame, 8,812 pixels changed by more than 15 luma levels from [uniform](../../gallery/2026-12-13/storm-276.jpg) to [travelling](../../gallery/2026-12-13/storm-279.jpg) wind. One crossed that threshold in the calm pair 277 and 280, zero in 279 and replay 282. Mean absolute luma differences were 1.105, 0.125 and 0.138 respectively. Small differences remain in the final image. The unit test checks translated pressure after 7,600 seconds and an 87 m camera shift on each axis.

## Local air: fog, haze, mist and rain shafts (2026-12-24)

[ADR 0110](../../docs/decisions/0110-local-weather-air.md), crate `stw-weather`. Runs with `--clouds`.

- Inputs: world clock, sun, published cloud field, generated terrain. Nothing is stored between frames.
- Outputs: passes `weather.map`, `weather.air`, `weather.air_composite`, all in the timing group `weather.air`.
- `--weather auto` is the default: dawn valley fog on calm days, haze, and multi-day winter inversions. `off` disables it.
- `--weather storm` builds a deck from 11:30 local solar time, rains from about 14:10 to 17:30, clears by 19:10 and leaves mist in the canyons and drying ground. Above the freezing level it snows. Overrides follow a comma: `storm,mist=0`, `fog=1,haze=0.5`. Keys: fog, haze, mist, rain, tau, wet, deck.
- Review views: `layers/weather/tools/set.sh OUT all`.

Limits: fog does not dim the sun on the ground under it. Wetness is one value for the view, not a record of where a shaft passed. The deck amount is prescribed, not a forecast.
