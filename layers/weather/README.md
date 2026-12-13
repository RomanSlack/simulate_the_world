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
