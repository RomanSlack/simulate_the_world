# Light on 1 May: the air by month, and the sun and sky of spring

Moment: 1 May 2026, 08:00, 13:00 and 19:00 MDT, Valley View stand (sun 16.5, 64.0 and 14.5 deg high, azimuth 84, 166, 278) and `olympus-air`. "Measured" is a station; "reference" is libRadtran 2.0.6; "engine" is the CPU model (`valley-bench`, ground albedo 0.12).

## Air by month: measured, and what the engine held

Before 2026-12-25 aerosol, ozone and air density were constants (AOD 0.050 with `--stand`, 0.082 in the Dive; ozone 336 DU); water vapour is not modelled.

| Month | AOD 550 p25 | p50 | p75 | Angstrom p50 | Water p50 (cm) | Ozone p50 (DU) | Engine AOD now |
|---|---|---|---|---|---|---|---|
| Jan | 0.023 | 0.031 | 0.041 | 1.28 | 0.45 | 315 | 0.024 |
| Feb | 0.024 | 0.032 | 0.043 | 1.17 | 0.40 | 327 | 0.025 |
| Mar | 0.033 | 0.043 | 0.056 | 1.13 | 0.54 | 333 | 0.034 |
| Apr | 0.043 | 0.059 | 0.073 | 0.97 | 0.65 | 336 | 0.045 |
| May | 0.048 | 0.062 | 0.082 | 1.03 | 0.84 | 331 | 0.050 |
| Jun | 0.048 | 0.065 | 0.082 | 1.11 | 1.00 | 309 | 0.050 |
| Jul | 0.049 | 0.071 | 0.114 | 1.35 | 1.27 | 297 | 0.050 |
| Aug | 0.059 | 0.079 | 0.140 | 1.48 | 1.26 | 293 | 0.061 |
| Sep | 0.042 | 0.063 | 0.114 | 1.29 | 0.95 | 284 | 0.044 |
| Oct | 0.023 | 0.034 | 0.048 | 1.11 | 0.67 | 272 | 0.024 |
| Nov | 0.020 | 0.028 | 0.039 | 1.23 | 0.51 | 277 | 0.021 |
| Dec | 0.021 | 0.027 | 0.035 | 1.24 | 0.41 | 299 | 0.022 |

- Aerosol and water: AERONET NEON_ONAQ [1], 2,653 days, `layers/atmosphere/tools/reference/season_air.py`. Ozone: Boulder Dobson [2], 2005 to 2026, medians of all observations.
- **Spring is not clearer than June.** 16 April to 15 May: p10 0.039, p25 0.049, p50 0.062. The clear season is October to February, at half of June's column. The lower quartile keeps ADR 0021's rule; the cleanest tenth of May days (0.039) is the most a storm's washing can be worth.
- Michalsky and LeBaron [3] also find Salt Lake City's peaks in mid-spring (coarse dust) and mid-summer (fine smoke). I read a summary of the abstract, not the paper.
- Ozone needs nothing in spring (336 DU measured, 336 held). In October the engine holds 24% too much: under 1% of red light by day, not tested in twilight.
- Limits: a desert site 350 m above the valley floor, on days with the sun out. City haze and inversions are not in it. In October the city's clean days read nearer 0.035 (season-autumn); ADR 0021 leaves human haze out.

## Sun and sky in Salt Lake City

NOAA SOLRAD `slc` [4], 16 April to 15 May, 2011 to 2025, clear minutes by hour-1300's test, W/m2 at 1 AU, mean of the morning and afternoon figures:

| Sun | Clear half days | DNI p50 | DHI/GHI p25, p50 | cleanest quarter DNI, DHI/GHI | reference AOD 0.050 | 0.080 | July p50 (hour-1300) |
|---|---|---|---|---|---|---|---|
| 14.5 | 147 | 665 | 0.224, 0.243 | 706, 0.210 | 737, 0.212 | 684, 0.252 | 628, 0.255 (15 deg) |
| 16.5 | 152 | 706 | 0.204, 0.220 | 743, 0.193 | 773, 0.195 | 723, 0.232 | |
| 64 | 61 | 990 | 0.087, 0.094 | 1,011, 0.085 | 1,042, 0.088 | 1,018, 0.106 | 936, 0.111 (60 deg) |

The sky's share on clean spring days is the reference's at AOD 0.050 within 4%, so 0.050 also holds on the valley floor in May. The beam is 3 to 4% above the clean quarter. The median spring day is clearer than the median July day, which carries smoke; the clean quarters are alike.

## Engine against the reference, AOD 0.050

| Sun | Beam klx, CCT: engine | reference | Sky klx, CCT: engine | reference | Sky share of lux | b/g of sky light |
|---|---|---|---|---|---|---|
| 14.5 | 70.8, 4571 | 70.0, 4538 | 6.47, 12071 | 6.69, 12596 | 0.267, 0.276 | 1.53, 1.55 |
| 16.5 | 76.0, 4685 | 75.3, 4658 | 6.86, 12301 | 7.08, 12845 | 0.241, 0.249 | 1.55, 1.57 |
| 64 | 110.5, 5439 | 110.3, 5436 | 10.59, 13488 | 10.64, 14245 | 0.096, 0.097 | 1.64, 1.67 |

Sun and level sky are right for spring. These ran before the four-band sky (ADR 0144) was merged.

## Far slopes (engine transmittance at 550 nm, before ADR 0301's deeper haze)

| | Olympus 9 km | Twin Peaks 17 km | Lone Peak 21 km |
|---|---|---|---|
| 0.024 (October) | 0.85 | 0.74 | 0.68 |
| 0.047 (1 May) | 0.78 | 0.64 | 0.57 |
| 0.050 (June) | 0.77 | 0.63 | 0.55 |

## What is wrong on 1 May (seen in the pictures, cause read in the code)

1. The valley floor is straw: `grass` holds the cured share of 25 June on every date. Bounce from the meadow is straw-coloured too.
2. Oak is in full leaf up to the rock: `LEAF_OUT_DOY` 110 for every broadleaf at every height.
3. No spring snow in 2026: the data exist for 2012-05-10, not for May 2026. On 2012-05-10 at 15:00 MDT (`--snow`, EV100 14.8) crest and slopes share one exposure well: snow at code 236, none of it white in all channels, 3.5% clipped in one, green slopes at 65 to 89 (one picture).
4. Faces turned from the sun are too dark (hour-0800, hour-1300: x 0.47, light from the valley floor missing).

On the merged tree (ADR 0144 and 0301) October goes from 14.8 to 11.8 W m^-2 of sky light (green) and from 151 to 157 of sun between AOD 0.050 and 0.024.

Not examined: light through young leaves (the engine has no spring leaf).

Sources: [1] aeronet.gsfc.nasa.gov, version 3 level 2.0 daily, PI J. Csavina. [2] gml.noaa.gov/aftp/ozwv/Dobson/dobson_toBLD.txt. [3] J. Geophys. Res. Atmos. 118, 3271-3277, 2013, doi 10.1002/jgrd.50329. [4] gml.noaa.gov/aftp/data/radiation/solrad/slc.
