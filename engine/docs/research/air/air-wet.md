# The hours after rain

Model: `layers/weather/src/after_rain.rs` (ADR 0307). Its tests hold it to these numbers.
R = ran here, S = source opened, A = quoted from a search summary (source not opened), E = estimate.

## What the engine did before (read, commit e69eec63)

| Question | Answer |
|---|---|
| Does haze clear after rain? | No. Aerosol came only from `--aod` or the preset; no code path from rain to it. |
| Does the sky brighten? | Only through the clouds: less cover, higher `sky_ratio`. The clear air stayed the same. |
| Do all layers darken together? | No. `rp.shower.x` was read in `app.slang` alone, for ground between plants, near and far. Loose stone and full grass pixels return before that line. Shrubs, trunks, needles and leaves have no wet state. |
| Does it dry by sun and slope? | No. One number for the place: e-fold 38 s (Rain preset) or 1.6 h (`--weather storm`), the same on every slope. |
| Is it a function of the clock? | `--weather storm` yes, the Rain preset no (frame by frame state). |

## Air

| Quantity | Measured | Model | |
|---|---|---|---|
| PM2.5 washout, US, hourly | 0.0404 R^0.595 per h; -10% at 3 to 4 mm/h, -18% at 15 mm/h | same law; -8%, -18% | S 1 |
| PM2.5 lost after more than 50 mm, eastern China | about 50% | 61% at 5 mm/h for 10 h | S 2 |
| Refill, first day | 0.46 ug/m3 per h of a 30 ug/m3 gap | e-fold 65 h | S 2 |
| AOD 550, NEON_ONAQ, May to Sep 2015 to 2025, day before and day after rain of 5 mm or more at SLC | 0.065 (n 49), 0.052 (n 25) | 0.86 to 0.9 of usual | R 3 |
| The same, paired days, 5 mm / 10 mm | ratio 1.00 (0.66 to 1.39) / 0.84 (0.66 to 1.07) | | R 3 |
| Airport visibility | 10 miles before, during and after: the report stops there | none | R 4 |

**Rain alone clears about a tenth to a fifth of the haze.** Single days scatter by a factor of two, because the air mass changes too. "Crystal clear after rain" should not come from this term.

Air at Salt Lake City airport after 166 summer rains of 2 mm or more (R 4). Median rain: 4.6 mm in 3 h. Temperature minus dew point, C:

| Hours after | 0 | 1 | 2 | 4 | 8 | 12 | 18 | 24 |
|---|---|---|---|---|---|---|---|---|
| Rain ends 9 to 16 h | 4.4 | 6.7 | 7.8 | 10.0 | 5.6 | 5.6 | 10.6 | 18.9 |
| 16 to 22 h | 3.3 | 3.3 | 3.3 | 4.4 | 5.0 | 7.2 | 16.1 | 14.4 |
| At night | 2.2 | 2.2 | 2.8 | 4.4 | 12.2 | 16.7 | 10.6 | 7.2 |

- Model within 3.2 C at 14 of these points (tested). Relative humidity at rain's end: 74, 80 and 86%.
- Haze growth belongs to haze-b2 (IMPROVE f(RH), ADR 0184): it takes RH from `spread_c`. From 54 to 74% RH scattering grows by about a fifth, as much as the rain removed, so haze near the ground does not thin until the air dries.
- Cloud below 600 m at the airport: 21% of rains at their end, 16, 9, 3% after 1, 2, 4 h. Base by 125 m per C: 550 m, then 830 m after an hour. Canyon clouds are the exception, gone in 4 h.
- Mist over wet ground: mixing of ground and air. With ground 7 C warmer it forms at a spread of 0.2 C, not at 2.2 C. The airport median never gives mist; it needs hollows and forest. No measured extinction found.

## Ground

| Quantity | Measured | Model | |
|---|---|---|---|
| Wet over dry albedo, 32 weathered concretes with basalt, granite, plagioclase, chert | median 0.55 | bias 0.002, rms 0.043 | S 5 |
| Sand, black mould | 0.182 to 0.091, 0.141 to 0.084 | in the same fit | S 6 |
| Valley soils R/G/B, moist over dry | 0.36 / 0.32 / 0.28 | `app.slang` (weather) | measured-optics.md |
| Wet subalpine canopy US-NR1 | 0.02 mm/h at night, 0.08 at midday, dry after 14 h | the same rates, 11 to 19 h | S 7 |
| Sand: darkness against water | flat from 5 to 25% water | full from 16% of the store | S 8 |
| Soil water given off freely | 2 to 12 mm | 5 mm | A 9 |
| Rock 0.3 mm, leaf 0.15 mm | none found | | E |
| Wet bark, wet leaves, wet quartzite | none found | bark as rock | E |

Lekner and Dorf's film gives 1.07 to 1.10 for the extra absorption. That is 0.04 too bright for the concretes; 1.3 was fitted.

## Sources

1. Neupane et al., PM removal by precipitation, PMC13622851, table 1.
2. Atmosphere 2021, 12, 759 (6,882 rains).
3. AERONET v3 level 2.0, NEON_ONAQ, with rain from 4. The site is 70 km from the gauge.
4. Iowa State ASOS archive, KSLC hourly, 2013 to 2025.
5. LBNL-48334, surfaces WE5 (dry) and WE4 (wetted).
6. Lekner and Dorf 1988, Appl. Opt. 27, 1278. Twomey et al. 1986 was not available.
7. EGUsphere 2025-1755, abstract.
8. PLOS ONE 9, e112151.
9. FAO 56 through search summaries only.
