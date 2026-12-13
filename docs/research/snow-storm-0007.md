# Snow event trial, 2026-12-13

## Reproduction

Run apps/stw with --snow and STW_SNOW_EVENT=layers/snow-ice/tools/thaw.json.
Use --utc 2012-06-25T17:00 --clock-rate 1 --path layers/snow-ice/tools/walkway.path.toml
--once --forest --trees --shrubs --grass --clouds --clouds-profile valley-view
--clouds-snapshot winter-overcast for the forest. The Sundial path in the same
directory faces the mountain. These are synthetic loads on a bare summer
control to isolate deposition and complete clearing. Neither the summer
lighting nor the prescribed winter deck is a historical reconstruction.

The input rows are elapsed hours, precipitation (mm water per hour), Celsius,
east and north wind (m/s), and normalized shortwave forcing. Interpolate on
five-minute intervals up to 31 days. The fixture advances 10,800 seconds of
forcing per second of animation. Flakes, camera and illumination use normal
time. For a walk at hour five, set start_utc_s to 1340622000 and
seconds_per_second to 1. A seek samples the two neighboring integrated states.
The last state holds when the series ends, with precipitation off.

## What is grounded in observation

* [HEC-HMS temperature index](https://www.hec.usace.army.mil/confluence/hmsdocs/hmstrm/snow-accumulation-and-melt/temperature-index-method)
  motivates separate ice, cold deficit, retained liquid, refreezing and outflow.
  The dry and rainy melt factors here are 3.5 and 4.5 mm per Celsius day.
  The 5 percent liquid capacity, cooling and additional shortwave melt are
  trial coefficients. This is a reduced model, without full energy balance.
* [Judson and Doesken](https://climate.colostate.edu/pdfs/Judson_Doesken_DensityFreshFallenSnow_BAMS.pdf)
  document variable fresh snow density. Temperature and wind drive an
  experimental 62 to 200 kg/m³ fresh density here. Settling changes volume.
* [Hedstrom and Pomeroy](https://research-groups.usask.ca/hydrology/documents/pubs/papers/hedstrom_pomeroy_1998.pdf)
  motivate finite interception and delayed unloading. The modeled stand
  catches up to 44 percent of incoming snow until saturated. Wind unloads
  snow onto the ground. Warm drip enters the liquid store.
* [Pine stand lidar](https://agupubs.onlinelibrary.wiley.com/doi/10.1002/2014WR016496)
  motivates thinner deposits near trunks. [Multi-site observations](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2020WR027522)
  motivate separate melt timing. Local transfer functions are visual
  approximations. They have no fitted Wasatch coefficients.

## Limits and measurements

The event has a 38 km test radius with a smooth fade beyond 60 percent.
Snow depth at hour nine is 124 mm in each column. By hour 17, shaded and
exposed depths are 51 and 36 mm. After refreezing at hour 23 the retained
liquid is zero. At hour 36 only the shaded column has snow (9 mm). Both are
clear at hour 44. These are model outputs. The event does not thaw measured
background snow. The plant pass and wet soil use a nearby average. The
terrain uses aspect, an integrated snowfall wind and filtered relief. Slope
and tree effects are cover proxies, so per-column water closure does not
establish spatial mass closure. Meltwater darkens the ground but is not
routed to channels. Rain enters the balance without a rain rendering pass.

## Integrated forest trial 08

L40S, exclusive GPU lock, 1920x1080 headless, per-pass profiling, 1,501
samples per arm, synthetic winter-overcast, fixed forest camera. Compare
the same measured snow, clouds and vegetation with and without the added
storm at 943210cd. This predates the near-trunk thinning trial. The shared
desktop was not used. P0 median clocks were 2370 and 2385 MHz against
2520 MHz max. Zero of 127 and 125 busy samples fell below 90 percent.
These are exploratory timings, with one run per arm.

| Metric | Off | Event |
|---|---:|---:|
| Wall p99 ms, 1,500 intervals | 11.761 | 11.453 |
| Wall maximum ms including startup | 255.253 | 264.265 |
| Intervals above 33.33 ms including startup | 2 | 2 |
| Mean fps after 60 intervals | 117.73 | 117.89 |
| Warm wall p99 ms | 10.227 | 10.195 |
| Warm GPU p99 ms | 9.650 | 9.726 |
| Warm snow_ice.cover p99 ms | 0.258 | 0.527 |
| Warm weather.snowfall p99 ms | absent | 0.049 |

No claim of a speedup. Ground coverage costs another 0.269 ms at p99 in
this comparison. Testing partial cover against a saturated baseline and
profiling the filtered noise loop are the next performance checks. The
forest occludes much of the sky. This does not qualify mountain views or
the reference desktop Dive.

## Visual review

Replays 01 through 05 exposed dark trunks, missing fallen timber caps and a
bright atmospheric veil. The beam now passes through the cloud column and
the bark receives snow bounce. The overcast and broken decks can shade the
same forest clearing. Use the open Sundial camera to see the difference.
06 and 07 introduce relief-filtered patchiness. 09 and 10 test local
thinning. At 1.3 seconds a 204 by 33 crop around the right trunk shifted
from 144.52 to 143.60 mean video luma, while a control shifted from 160.19
to 160.61. Compression and the concurrent streamer change confound this
comparison. Treat the shelter result as inconclusive. A dedicated depth
diagnostic would separate it from grass burial, shading and video noise.
The nearest 16 root contacts cannot describe the whole stand.

11 shows aspect-dependent clearing over the ridge. Lake reflection still
uses a clear sky fallback under cloud and the reflected sky appears too
blue. Test a cloud-aware radiance input independently of the snow model.
The weather over the lake and its wave forcing are currently independent.

## Final trial 12

38f8adb8, L40S, exclusive GPU lock, 1080p, per-pass profiling, winter-broken,
--step 2. Each camera plays the same synthetic weather sequence with 750
wall intervals. A warm run excludes the first 60 intervals. No recording,
no desktop interaction. P0 median 2415 and 2520 MHz. All 63 and 74 busy
samples respectively exceeded 90 percent of the 2520 MHz maximum.

| Metric | Forest | Sundial |
|---|---:|---:|
| Mean fps including startup | 112.00 | 96.85 |
| Wall p99 ms including startup | 12.042 | 13.186 |
| Wall max ms including startup | 237.046 | 255.176 |
| Intervals over 33.33 ms including startup | 3 | 2 |
| Warm mean fps | 120.40 | 102.46 |
| Warm wall p99 ms | 9.686 | 11.323 |
| Warm GPU p99 ms | 9.287 | 11.053 |
| Warm intervals over 33.33 ms | 0 | 0 |

The ridge misses 10 ms GPU p99. The cloud-only comparison in the clouds
README uses a different winter date, solar angle, pitch and cloud sampling.
These results are specific to the two fixed cameras. All 84 release tests
passed across stw-app, stw-snow-ice, stw-grass, stw-trees-broadleaf and
stw-clouds. The separate quick benchmark repeated all paths but failed
clock validation. No RTX 4070 SUPER gate was run.
