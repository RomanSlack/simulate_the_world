---
id: weather-0012
layer: weather
title: One shared rule for rain or snow, used by weather and snow-ice
status: open
owner:
branch:
claimed_at:
depends: []
metric: difference in snow share between weather and snow-ice at equal air temperature (now up to 0.23, near 0 C, calculated; target 0)
---
**Goal.** Falling and lying precipitation change from rain to snow by the same function of the same input.

**Needs an ADR first.** This changes two layers and adds a shared contract (AGENTS.md, hard rule 8). It is not written yet; the lead gives the number. It has to decide which layer publishes the function (today neither crate depends on the other), its input, and the threshold.

**Today** (read at 5d9e9faa3)
- `layers/weather/src/day.rs:55`, `snow_share(unix_s, lat_deg, altitude_m)`: makes a temperature from date and height, then `1 - smooth(-0.5, 2, t)`: half snow at 0.75 C. Called in `apps/stw/src/engine.rs:1827`.
- `layers/snow-ice/src/storm.rs:88`, `snow_share(temp)`: `(2 - temp) / 3`, clamped: half snow at 0.5 C. Called in lines 29, 303 and 304.
- A signature and an ignored test exist on `swarm/hold-storm` (41c3ff1c8): `layers/weather/README.md`, "Proposed: one function for snow or rain", and `tests/storm_contract.rs`. Start there.

**Proposal: half snow at 2.0 C**, `1 - smooth(0, 4, t)`. Recount of 206,103 reports of Salt Lake City airport, 2005 to 2025 ([archive](https://mesonet.agron.iastate.edu/request/download.phtml)), reports with rain or snow in them, mixed ones as half; last row calculated:

| air temperature, C | 0 | 1.0 | 1.5 | 2.0 | 3.0 | 4.0 |
|---|---|---|---|---|---|---|
| snow, counted | .98 | .87 | .68 | .51 | .26 | .06 |
| snow, proposed curve | 1 | .84 | .68 | .50 | .16 | 0 |

**Valley evidence only.** The value at the peaks is unknown. [Jennings et al. 2018](https://pmc.ncbi.nlm.nih.gov/articles/PMC5861046/) has 1.0 C as the mean of 6,883 stations, 1.7 C at 70 to 80 kPa, 0.7 C at 90 to 100% humidity and 2.2 C at 70 to 80%, and up to about 3.8 C in the Intermountain West and Rockies. Thin air speaks for a higher value up there, damp air in cloud for a lower one.

**What would settle the peaks**
1. Count the airport reports again by wet bulb temperature (temperature, dew point and pressure are in the same archive). A flake in dry air cools by evaporation, so a wet bulb threshold may hold at every height where an air temperature threshold does not.
2. Test it on a station at height that reports rain or snow with temperature and humidity. None has been looked for yet.
3. If it holds, the function takes the wet bulb temperature and both layers must supply humidity. If not, or if no such station exists, keep 2.0 C in air temperature and say so in the ADR.

**Acceptance**
- `weather` and `snow-ice` call the same function; no second formula is left (`git grep snow_share`).
- A CPU test compares the share used by both layers from -10 to 10 C in steps of 0.1 C: equal at every temperature. It fails on today's code. The ignored tests on `swarm/hold-storm` run without `ignore`, or say what still blocks them.
- A test holds the function to the counted row above within 0.12.
- One snow view before and after, same pose, daylight, with an event that keeps the air between 1 and 2 C (at 1.5 C the ground rule goes from .17 to .68 snow). Outside -1 to 4 C the picture must not change.

**Not part of this task.** `day.rs:56` takes 6 C off the monthly mean in every storm, so the valley stays all snow from December to February whatever the threshold. In the reports the mean temperature during rain or snow is -0.6 C in December, -0.4 in January and 0.1 in February. An event file gives one temperature and does not say for which height. Both need their own task.
