# The winter cold-air pool of the Salt Lake valley

Lane air-inversion, 2026-12-25. Model: `layers/weather/src/pool.rs`, `shaders/pool.slang`, [ADR 0303](../../decisions/0303-cold-air-pool.md).

**This world has no city.** What stays of a Salt Lake "inversion" is cold air, damp haze, low cloud and fog under a sharp flat top. Every visibility measured there includes smoke, so it is an upper bound for our haze. Fog and low cloud, temperature and height do not depend on the smoke to first order.

## Measured

"Counted" means computed here from raw data: 1,757 soundings (00 and 12 UTC) and hourly reports of Salt Lake City airport, December to February, ten winters 2009/10 to 2018/19, from the [Iowa Environmental Mesonet](https://mesonet.agron.iastate.edu/). A pool is potential temperature at 2,500 m at least 8 K above the valley floor (the "strong" mark of PCAPS figure 3) in soundings that span a day or more. The top is the middle of the 100 m with the strongest rise of potential temperature. Heights are above the airport (1,288 m).

| Quantity | Value | Source |
|---|---|---|
| Share of winter time in a pool | 0.31 (December 0.37, January 0.45, February 0.08) | counted |
| Pools per winter, days per winter | 7.8, 27 | counted |
| Length, quartiles and 90 % | 1.5, 2.5, 4.5, 6.5 days, longest 11.5 | counted |
| Length, ten pools 2010/11 | 1.75 to 8.5 days | PCAPS table 1 |
| Height of the top, quartiles | 262, 492, 702 m | counted |
| The same at 05:00 and 17:00 | median 362 and 582 m | counted |
| Median top on day 0, 1, 2, 3, 4, 5, 6 | 607, 572, 452, 437, 372, 362, 352 m | counted |
| Smoke layer depth | about 400 m on average, 400 to 800 m in January 2017 | UWFPS report, citing Young and Whiteman |
| Lowering top at the start, erosion at the end | 1,200 to 400 m in five days, 100 to 200 m on the last day | UWFPS report, section 3.4 |
| Warmer above the top by | median 4 K, 90 % 10 K, 23 January 2013: 12 to 20 K | counted |
| Heat deficit | median 8.1 MJ/m2 (threshold for a pool 4.04) | counted, UWFPS report |
| Humidity below the top | 12 UTC median 80 %, 00 UTC 68 %; day 0 66 %, day 4 84 % | counted |
| Temperature on the floor | median -4 C at 05:00, -0.5 C at 17:00 | counted |
| Visibility 0.25 miles or less | 5.8 % of the hours in a pool, 2.1 % of all winter hours | counted |
| Dense fog at the surface, January | 3.4 % of hours, 58 hours a season, most 06:00 to 08:00, least 12:00 to 16:00 | NWS SLC TA 04-01, 1971 to 2001 |
| Visibility under 1 km | 8.1 % of the hours in a pool | counted |
| Ceiling below 900 m | 15.6 % of the hours in a pool, 0.19 at night, 0.08 at noon | counted |
| Visibility in fog | often 366 m (1,200 ft) or less | NWS SLC TA 04-01 |

**How it works** (PCAPS, UWFPS, NWS). Warm air sinks onto cold air left by a storm, best over snow. The haze is deepest around 17:00 and thinnest at night. Low cloud forms in the evening between the capping layer and the air mixed by day, its base sinks through the night and fog reaches the ground before dawn. It breaks up between 09:00 and noon. A tower 114 m up reports dense fog without fog at the ground in 46 % of cases. A pool ends within hours: wind ahead of the next front eats it from above and from the south, or cold air aloft removes the lid.

**January 2013**, the engine's snow scene: storm to the 12th, no pool to the 15th, then a top at 1,130, 860, 610, 540, 490, 550, 460 and 530 m on the 16th to 23rd, gone on the 28th. Low cloud each morning of the 17th to 20th, fog on the 18th, 26th and 27th. The model uses these days as they were, also 2 to 8 February 2013.

## Model against measurement (tests in `pool.rs`)

| | Measured | Model, 60 winters |
|---|---|---|
| Share of December to February | 0.31 | 0.26 |
| Pools per winter | 7.8 | 8.4 |
| Top, quartiles (m) | 262, 492, 702 | 359, 468, 591 |
| Fog at the ground, share of pool hours | 0.081 | 0.074 |
| Fog or low cloud | 0.24 | 0.22 |

The model's spread of heights is narrower: the soundings also catch the shallow surface inversion at dawn, a second layer the model does not have. Fog that lasts past noon (5 % of afternoons) is missing.

## Estimated, not measured

- Haze without a city: dry extinction 0.022 per km, 12 % more each day, times damp growth (kappa 0.3). That gives 0.03 to 0.10 per km. Smoke winters measured about ten times as much. Nobody measured this valley without people.
- Fog extinction 0.010 per m, a visibility of 300 m, chosen from the runway reports above.
- Rounding of the top: 60 m for haze, 20 m for cloud. Only three soundings had enough levels at the top to measure it (65 to 92 m for temperature), so this is a guess.

## Sources opened

- Lareau et al. 2013, The Persistent Cold-Air Pool Study, BAMS ([proof](https://home.chpc.utah.edu/~u0559900/STI/PCAPS_BAMS_proofs.pdf)).
- Hoch and Crosman, UWFPS final report to the Utah Division of Air Quality ([PDF](https://www.inscc.utah.edu/~hoch/AIRQUAL_2016-2017/Reports/Report_to_UDAQ/Final_Report_to_UDAQ_UWFPS_SWHoch_ECrosman.pdf)).
- NWS Western Region Technical Attachment 04-01, dense fog at Salt Lake City ([PDF](https://www.weather.gov/media/wrh/online_publications/TAs/ta0401.pdf)).
