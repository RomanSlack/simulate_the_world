# Clouds of a Wasatch summer day, in numbers

scout-cloudstats, 2026-12-25. Adds to `clouds-orbit-to-ground.md` (orbit view, size laws). FIRST VERSION: satellite and photo rows still to come.
Hours are MDT (UTC-6) unless marked. AGL is above Salt Lake City airport (KSLC, 1,288 m).

## Measured

| Quantity | Value | Place, season | Method | Source |
|---|---|---|---|---|
| Lowest cloud layer between 1.2 and 4.6 km AGL, 14 to 18 h | median 3,050 m AGL (quartiles 2,740 and 3,350), 4,340 m above sea | KSLC, JJA 2016 to 2025, about 830 reports per hour | own count of routine METARs (heights are reported in 1,000 ft steps up here) | [1] |
| The same at 12 h | median 2,740 m AGL (2,440 to 3,350) | same | same | [1] |
| Hours with such a layer | 65% at 10 h, 79% at 12 h, 90% at 14 h, 92% at 15 h, 79% at 20 h | same | same | [1] |
| Greatest cover of any layer, 15 h: clear, few, scattered, broken, overcast | 4, 33, 32, 30, 1% | same | same | [1] |
| The same at 10 h | 15, 34, 20, 29, 2% | same | same | [1] |
| Kind of afternoon (median of 12 to 18 h): clear, few, scattered, broken, overcast | June 3, 35, 24, 36, 2%; July 3, 37, 32, 28, 1%; August 8, 34, 29, 29, 0% | same, 300, 310 and 310 days | same | [1] |
| Towering cumulus in the report | 5% of hours at 10 h, 19% at 12 h, 33% at 14 h, 37% at 15 h, 24% at 18 h, 10% at 20 h | same | word count TCU | [1] |
| Condensation level of a parcel from the lowest 100 hPa, evening sounding | median 3,510 m AGL (quartiles 2,970 and 3,930); 3,530 m on evenings when the mixed layer reaches it | KSLC, JJA 2016 to 2025, 914 soundings at 00 UTC | own calculation | [2] |
| Evenings when the mixed layer comes within 200 m of it | 34% June, 37% July, 28% August | same | same | [2] |
| Freezing level | median 5,050 m above sea (4,780 to 5,340) | same | same | [2] |
| Condensation level from hourly normals, 125 m per K of dew point spread | July: 2,630 m at 10, 3,090 m at 12, 3,330 m at 14, 3,450 m at 16, 2,570 m at 20 (hour as in the file) | KSLC, 1991 to 2020 | own calculation | [3] |
| Cloud thickness over chord length | mostly 0.25 to 2, no single relation | Oklahoma, summers 2000 to 2004, fair-weather cumulus | cloud radar | [4] |
| Mean chord length | about 1 km (exponential law, B = 0.93 to 1.1 per km) | same | radar time times wind | [4] |
| Edge: rise of liquid water | at least 0.02 g/m3 per m in over 75% of passes, greatest about 0.15 | Florida cumulus, 1995 | aircraft, 10 Hz | [5] |

## The engine now (`origin/swarm/2026-12-25`)

- Default sky `era5-2012-06-25T18` (`apps/stw/src/engine.rs:2411`): no low cloud over the valley or the Wasatch, 12 to 18% mid cloud from 4,760 to 5,290 m.
- The home view uses `-blcu` snapshots (`pipeline/clouds/bl_cumulus.py`): base 5,230 to 5,580 m above the ellipsoid, about 3,950 to 4,300 m above the airport; cover 0.07 to 0.14 from 19 to 21 UTC.
- KSLC reported FEW090 at 21:53 UTC that day: 2,740 m AGL. The engine base is about 1.4 km above it.

## Sources

1. Iowa Environmental Mesonet, KSLC METAR archive: https://mesonet.agron.iastate.edu/request/download.phtml
2. Iowa Environmental Mesonet, KSLC soundings: https://mesonet.agron.iastate.edu/archive/raob/
3. NCEI hourly normals, USW00024127: https://www.ncei.noaa.gov/data/normals-hourly/1991-2020/access/USW00024127.csv
4. Berg, Kassianov, Long and Gustafson 2006, ARM meeting: https://arm.gov/publications/proceedings/conf16/extended_abs/berg_lk.pdf
5. Blyth, Lasher-Trapp and Cooper, AMS conference paper 5.1: https://ams.confex.com/ams/pdfpapers/42299.pdf
