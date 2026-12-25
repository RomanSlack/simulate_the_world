# Wildfire smoke over northern Utah: what was measured

Lane air-smoke, 2026-12-25. State: ADR 0304. Code: `layers/atmosphere/src/smoke.rs`, optics and days
`smoke_table.rs` (made by `layers/atmosphere/tools/reference/smoke_optics.py`), slot `ExtraAerosol` in `params.rs`.
All numbers below were computed from the station data itself on 2026-12-25; nothing is quoted from a paper.

**Stations.** AERONET v3 NEON_ONAQ (40.18 N 112.45 W, 1,656 m, 53 km south-west of the city): direct sun level 2.0,
daily means June to October 2015 to 2025, and almucantar inversions level 1.5. NOAA SOLRAD Salt Lake City
(40.77 N 111.95 W, 1,288 m): direct, diffuse, 1-min means. ASOS KSLC: hourly visibility, capped at 16.1 km (10 miles).

## Optical depth and frequency
Daily AOD at 550 nm, all days with a measurement:

| month | days | 10% | median | 75% | 90% | 95% | 99% | largest |
|---|---|---|---|---|---|---|---|---|
| June | 285 | 0.032 | 0.064 | 0.082 | 0.113 | 0.134 | 0.202 | 0.244 |
| July | 312 | 0.035 | 0.070 | 0.113 | 0.164 | 0.251 | 0.524 | 0.693 |
| August | 292 | 0.044 | 0.078 | 0.138 | 0.271 | 0.439 | 0.802 | 1.125 |
| September | 264 | 0.029 | 0.063 | 0.116 | 0.223 | 0.312 | 0.782 | 1.436 |
| October | 213 | 0.018 | 0.034 | 0.048 | 0.068 | 0.084 | 0.254 | 0.312 |

Smoke days, July to September (AOD above 0.15 and Angstrom exponent 440-870 above 1.3 / of those above 0.3 / above 0.5):
2015 9/5/1, 2016 6/0/0, 2017 16/4/1, 2019 2/0/0, 2020 23/9/2, 2021 46/25/16, 2022 5/1/0, 2023 1/0/0, 2024 19/3/2,
2025 7/0/0. (2018 has 11 days of data and is left out.) Median 8 days a summer, mean 13; the spread between years is the
main fact. August 2021: 23 of 29 days. Most of August is clear.
An ordinary smoke day is 0.15 to 0.3, a heavy one 0.5 to 1.1.

## Optics
| | 440 nm | 675 nm | 870 nm | in the engine at 630/550/445 |
|---|---|---|---|---|
| single-scattering albedo, median [quartiles] | 0.948 [0.938 0.959] | 0.938 [0.921 0.954] | 0.918 [0.895 0.942] | 0.939 / 0.942 / 0.947 |
| asymmetry, median [quartiles] | 0.677 [0.665 0.686] | 0.596 [0.578 0.614] | 0.534 [0.517 0.561] | 0.608 / 0.633 / 0.671 |

205 retrievals on 53 days (AOD 440 at least 0.4, fine mode more than half the volume, sky residual under 6%). Phase
function: their geometric mean, as a table. Heavier smoke is a little whiter (0.957 at AOD 440 above 1.2) and its asymmetry
larger (0.702). Angstrom exponent 440-675: median 1.7 between 0.1 and 0.8, 1.5 above 0.8; the engine uses 1.66 (days above
0.4). The brief's 1.5 to 2 is right.

## Layer depth and visibility
Airport visibility, humidity below 60%, no other day type, by AOD at the same hour:

| AOD 550 | hours | median km | lower quartile | lowest tenth | below 16 km | depth = (AOD - 0.05) V / 3 |
|---|---|---|---|---|---|---|
| 0.08 | 2,654 | 16.1 (cap) | 16.1 | 16.1 | 1% | |
| 0.28 | 384 | 16.1 (cap) | 16.1 | 12.9 | 18% | |
| 0.49 | 134 | 16.1 (cap) | 12.9 | 11.3 | 49% | over 2.4 km |
| 0.70 | 69 | 11.3 | 9.7 | 8.0 | 74% | 2.4 km |
| 0.85 | 32 | 10.5 | 9.7 | 8.0 | 72% | 2.8 km |
| 1.22 | 23 | 11.3 | 8.0 | 6.4 | 83% | 4.4 km (part of it aloft) |

So the smoke is in the summer mixed layer: the engine mixes it evenly to 2.8 km above the valley floor (about 4,100 m,
over the summits). This is an equivalent depth from two instruments, not a lidar profile. With it, smoke of 0.65 gives an extinction
of 0.23 per km at the ground, visibility 13 km. Not modelled: smoke aloft with clear air below, seen on the heaviest days.

## Direct and diffuse light (W/m2, steady sun, SOLRAD medians; libRadtran with the optics above, kato2, 20 mm water, albedo 0.18)
| sun zenith | AOD | hours | direct, measured | direct, computed | diffuse, measured | diffuse, computed | diffuse share, measured / computed |
|---|---|---|---|---|---|---|---|
| 30 | 0.04 | 201 | 935 | 974 | 84 | 79 | 0.09 / 0.09 |
| 30 | 0.29 | 17 | 797 | 797 | 187 | 193 | 0.21 / 0.22 |
| 30 | 0.58 | 9 | 659 | 642 | 272 | 281 | 0.32 / 0.34 |
| 30 | 1.00 | 8 | 477 | 486 | 354 | 352 | 0.45 / 0.46 |
| 45 | 0.04 | 219 | 900 | 935 | 77 | 73 | 0.11 / 0.10 |
| 45 | 0.25 | 31 | 707 | 759 | 173 | 161 | 0.26 / 0.23 |
| 45 | 0.61 | 12 | 572 | 558 | 243 | 247 | 0.37 / 0.39 |
| 45 | 0.98 | 9 | 467 | 421 | 283 | 291 | 0.44 / 0.49 |
| 60 | 0.04 | 194 | 829 | 861 | 66 | 63 | 0.14 / 0.13 |
| 60 | 0.57 | 14 | 433 | 455 | 180 | 181 | 0.45 / 0.44 |
| 60 | 0.96 | 8 | 388 | 312 | 192 | 207 | 0.50 / 0.57 |
| 70 | 0.04 | 219 | 731 | 767 | 56 | 52 | 0.18 / 0.17 |
| 70 | 0.57 | 12 | 344 | 327 | 122 | 129 | 0.52 / 0.54 |

The two agree within the spread of the hours (10 to 20% of the direct light; the optical depth was measured 53 km away). So
the optics are right for the light on the ground, and libRadtran with them is the reference for the engine at its three
wavelengths, where no measurement exists (`layers/atmosphere/tests/extra_aerosol.rs`).
"hours" counts half-days with a steady sun near that zenith angle.

## The engine's sun and sky under smoke (CPU tables, monochromatic at 630/550/445 nm, per unit sun outside the air)
| sun height | smoke AOD | beam | beam, green and blue for red = 1 |
|---|---|---|---|
| 45 deg | 0 | 0.835 0.795 0.684 | 0.95 0.82 |
| 45 deg | 0.55 | 0.449 0.365 0.227 | 0.81 0.51 |
| 45 deg | 0.95 | 0.286 0.208 0.101 | 0.73 0.35 |
| 10 deg | 0 | 0.496 0.408 0.224 | 0.82 0.45 |
| 10 deg | 0.25 | 0.159 0.098 0.029 | 0.62 0.18 |
| 10 deg | 0.55 | 0.040 0.018 0.003 | 0.44 0.06 |
| 10 deg | 0.95 | 0.0065 0.0018 0.0001 | 0.28 0.02 |

So the sun turns orange in ordinary smoke and red in heavy smoke at 10 degrees, with a beam of 1 to 8% of a clear evening's: no
shadows left. The beam agrees with libRadtran within 1.4% at 20 to 60 degrees; the 10 degree rows have no reference here.
The limits for sky light, and the forward cut that brings it there, are in ADR 0304.
