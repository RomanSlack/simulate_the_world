# Dust and seed fluff in the air of the Salt Lake valley

2026-12-25, lane air-dust, ADR 0302. **M** computed here from raw measurements, **P** published (abstract or paper
opened), **E** estimate. Scripts: `layers/atmosphere/tools/dust/`. Model: `src/dust.rs`, `src/motes.rs`.

## How often and when

| Quantity | Value | Source |
|---|---|---|
| Dust days at Salt Lake City airport (visibility 10 km or less, dust coded), 1997 to 2025 | 107 in 29 years, 3.7 a year | M, IEM archive of the station's reports |
| Same, by published climatologies since 1930 | 4.3 per water year; 4.7 a year | P [1], [2] |
| By month, January to December | 1 5 10 16 12 10 17 11 12 5 2 6 | M. [1] finds peaks in April and September |
| Reports by hour | 60% between 14 and 20 h, most at 18 h | M, agrees with [1] |
| Hours from first to last report of a day | median under 0.1, 90% under 2 | M |
| Cause, 33 events 2001 to 2010 | 16 cold front or trough from the west, 11 convection, 6 other | P [1] |
| Sources | Sevier and Tule dry lakes, Great Salt Lake Desert, Milford Flat burn | P [2] |

Reports before 1997 hardly ever code dust, so those years are left out. The rise from 2.8 a year (2010s) to 6.8 (2020s)
may be real or a change in coding; not examined.

Chance of a dust day by the day's strongest south wind (130 to 235 deg, 10 m), M:

| m/s | 8 to 10 | 10 to 12 | 12 to 14 | 14 to 16 | 16 to 18 | over 18 |
|---|---|---|---|---|---|---|
| March to August | 6 of 661 | 10 of 428 | 14 of 163 | 14 of 49 | 4 of 14 | 7 of 10 |
| September to February | 3 of 438 | 8 of 270 | 8 of 135 | 3 of 45 | 1 of 5 | 0 of 4 |

Dust is densest just **after** the wind turns: 61 of the worst reports have northwest wind (median visibility 6.4 km), 44
south wind (8.0 km). Around 74 fronts the mean extinction is highest in the first hour after the shift, about a half
after 2 to 4 h and gone by 5 h.

## How thick

| Quantity | Value | Source |
|---|---|---|
| Worst visibility of a dust day, 5 / 25 / 50 / 75% | 1.6 / 3.2 / 6.4 / 8.0 km; least 0.8 km | M |
| Extinction at the ground from it (3 / visibility) | 1.9 / 0.93 / 0.47 / 0.37 per km | M, 5% contrast |
| Mixed-layer depth at 17 h on 103 dust days, 10 / 25 / 50 / 75 / 90% | 0.7 / 1.2 / 2.6 / 3.7 / 4.4 km | M, KSLC soundings, +1.5 K |
| Aerosol optical depth, best single readings upwind at NEON ONAQ | 0.32 to 0.45 at Angstrom -0.01 to 0.17 | M, AERONET level 1.5, 4 days |
| Aerosol optical depth of the median reported dust day | 1.2 = 0.47 x 2.6 | E, assumes well mixed |
| PM10, storm of 8 July 2026, airport monitor | 665 ug/m3 | P, newspaper search excerpt only, not used |

The two optical depths agree better than they look: AERONET drops cloudy skies, so it misses the front itself, and
0.4 over 2.6 km is a visibility of 20 km, which the airport reports as "10 miles or more" with no dust.

## Colour

| Band (nm) | 630 | 550 | 445 | Source |
|---|---|---|---|---|
| Single-scattering albedo used | 0.980 | 0.974 | 0.953 | P [3] Table 5, Arizona, the only North American sample |
| Dust part of the ONAQ column | 0.99 (675) | | 0.93 (440) | M, 5 days, optical depth under 0.4: loose |
| Asymmetry | 0.730 | 0.731 | 0.736 | M |
| Phase at 0 / 10 / 60 / 120 / 180 deg, 1/sr | 19 / 1.23 / 0.042 / 0.013 / 0.023 | 25 / 1.17 / 0.043 / 0.014 / 0.023 | 39 / 1.06 / 0.043 / 0.013 / 0.022 | M |
| Angstrom exponent of extinction | 0.0 (five days: -0.09 to 0.18) | | | M |

Phase and exponent come from the five dustiest days, with the median of 343 clean days taken out of the column.

In the engine (CPU, sun 45 deg, visibility 8 km), blue over red falls from about 2.9 to 1.1 near the zenith and from 1.8 to
0.9 at 3 deg above the horizon: a white sky over a tan rim. There is no photo or spectrum of a Utah storm behind that check.

## One aerosol for two

The shared slot (ADR 0304, lane air-smoke) folds dust and clean air into one aerosol. Single scattering against dust
and clean air kept apart at every height (visibility 2 to 60 km, sun 10 to 60 deg up; tests/dust_air.rs):

| Eye above the valley floor | Largest error | Where |
|---|---|---|
| 2 m and 1,000 m | 5.3% | sun 10 deg up, 20 deg beside it |
| 6,000 m, looking down | 2.8% | |
| 6,000 m, looking up toward a low sun | **170 to 186%** | clean air above the dust borrows its forward peak |

So the slot is good inside the dust and for the ground seen from above, and wrong for the sun's surroundings from an
aircraft above it. The slot keeps the column; its 1 km nodes make the air at the ground 8% denser than asked.

**First picture (vv014, sun 21 deg up, 8 km visibility, RTX PRO 4500): not good yet.** Contrast and ridges fade without bands,
but the haze looks grey-blue instead of tan, and light on the ground falls from 131 to 57 W/m2 in green (43%). A rough
two-stream estimate gives about 60% (E). A libRadtran run with this dust is the next check.

## Near: what lights up in low sun

Estimates from size and optics. No measurement of fluff in air is behind them: two literature searches on fall speeds ended
in an error of the search tool and were not repeated.

| | Seed tuft | Grass pollen grain |
|---|---|---|
| Blocked area | 5e-6 m2 (8 mm across, a tenth covered) | 9.6e-10 m2 (35 um) |
| Fall | 0.2 m/s | 0.037 m/s (Stokes' law) |
| 5% contrast in one pixel, 25 deg from a low sun, shaded trees behind | 76 m | 1.0 m |
| Same, sun behind the eye | 10 m | under 0.2 m (E) |

**Grass pollen is not worth drawing:** one grain shows within 1 m and only before deep shade, and 200 grains
per m3 take less than 0.001% of the light over 10 m.
Fluff could show against the sun and before something dark. In the first pictures it did not: 6 pixels change by more
than 16 levels in tall grass, 191 looking down from 8 m, and the eye does not find them. About 0.015 tufts per m3 beside a tree: 25 million
seeds (E, order of magnitude) over 30 days of 12 h make 19 a second, through 600 m2 of air at 2 m/s. Season late May to
mid July, full in mid June (E; plant guides that search results quote give June to July, none could be opened).

## Sources

1. Massey, Steenburgh, Painter, 15th Conf. on Mountain Meteorology 2012, abstract 9.4 (of J. Appl. Meteorol. Climatol. 51, 1654). Paper itself not reachable.
2. Hahnenberger, Nicoll 2012, Atmos. Environ., doi 10.1016/j.atmosenv.2012.06.029, abstract at AGRIS.
3. Di Biagio et al. 2019, Atmos. Chem. Phys. 19, 15503, full paper.
4. Data: Iowa Environmental Mesonet (SLC reports 1973 to 2026, KSLC soundings); AERONET V3 NEON_ONAQ (direct sun level 2.0 and 1.5, almucantar level 1.5).
