# Haze with distance in Salt Lake Valley air

Measured 2026-12-25 by scout-haze. Extinction is at 550 nm in Mm-1 (1e-6 per m). VR is visual range, 3,912 / total extinction, in km.

**What the engine should change**
1. The default air has the right column and twice the haze at the ground. At AOD 0.05 the engine has 19.6 Mm-1 of aerosol; the remote Great Basin has 9.5 on days with that column. The haze reaches about 5 km effective height, not 2.55. VR goes from 133 to about 200 km.
2. Photo-matched views need the measured ground haze, not only a column. In today's profile: vv014 `--aod 0.03` (now 0.07), vv009 0.06 (now 0.075), vv001 0.09 (now 0.11). Once the profile changes, set these views by ground extinction: 12, 24, 37 Mm-1.
3. vv001: the air is right and the mountains are neither too blue nor too pale. The rest there is rock colour and rock contrast. Owner: rock, not haze.
4. vv009: the pale blue veil in the photo is not air. It does not grow with distance. Do not tune haze or plants on it. The rock behind it is whiter and brighter than ours. Owner: rock.
5. Winter lid: measured layer depth is 560 m over the valley floor, the engine has 330 m. Extinction should be natural haze; the published dense inversions are city smoke.

## Measured air

| Quantity | Value (spread) | Place, season | Method | Source |
|---|---|---|---|---|
| Column AOD 550, monthly median | Jan .031, Feb .032, Mar .043, Apr .059, May .062, Jun .065, Jul .071, Aug .079, Sep .063, Oct .034, Nov .028, Dec .027 | NEON_ONAQ, 1,656 m, 70 km W, 2015 to 2025, 2,656 days | sun photometer, level 2, daily; 500 nm moved to 550 with each day's exponent | [1] |
| Column AOD 550, June p10 / 25 / 75 / 90 | .032 / .048 / .082 / .113 | same | same | [1] |
| Same, August | .045 / .059 / .140 / .269 (smoke) | same | same | [1] |
| Column AOD over the city, median | Jan .04, Apr .11, Jul .11, Oct .05, Dec .03 | 40.6 N 111.9 W, 2005 to 2023 | CERES SYN1deg via NASA POWER, coarse cell (its header names CERES; our pages call this field MERRA-2) | [2] |
| Angstrom exponent 440 to 870, median (p25 to p75) | Jun 1.11 (.87 to 1.34), Jul 1.35 (1.09 to 1.62), Aug 1.48 (1.25 to 1.70), Jan 1.28 | NEON_ONAQ | sun photometer | [1] |
| Ground aerosol extinction p10 / 25 / 50 / 75 / 90 | 7.0 / 9.0 / 11.4 / 15.3 / 21.9 | Great Basin NP, 2,066 m, June to August 1992 to 2025, 952 days | IMPROVE filters, 24 h, reconstructed extinction | [3] |
| Same | 14.1 / 17.3 / 21.3 / 26.6 / 33.8 | Lone Peak, 1,768 m, June to August 1993 to 2001, 178 days | same; city air reaches it | [3] |
| Same | 7.6 / 9.5 / 11.9 / 15.5 / 23.5 | Capitol Reef, June to August, 700 days | same | [3] |
| Same, December to February | 2.1 / 3.0 / 5.1 / 7.9 / 12.5 | Great Basin NP, 884 days | same | [3] |
| Same, December to February | 8.5 / 12.6 / 19.9 / 41.8 / 66.7, p99 142 | Lone Peak, 177 days | same | [3] |
| VR on clean / median / hazy summer days (p90, p50, p10) | 244 / 192 / 127 | Great Basin NP | from the above, Rayleigh 9 | [3] |
| VR, same | 162 / 125 / 89 | Lone Peak | Rayleigh 10 | [3] |
| Lone Peak over Great Basin, same summer days | 1.73 (1.40 to 2.24), n 173 | | the city's share | [3] |
| Fine PM2.5, county median, June to August | 6.0 (p10 4.3, p90 9.7 to 12.9) ug/m3 | Salt Lake County, 2015 and 2016 | daily monitors | [4] |
| Extinction per fine mass, summer | 3.3 (3.1 to 3.5) m2/g, plus 3.6 for coarse dust | Lone Peak | ratio within [3] | [3] |

**Effective height** = column / ground extinction, same days, ONAQ over Great Basin NP, June to August (300 days, r .77):

| AOD bin | days | ground Mm-1, median (IQR) | effective height km |
|---|---|---|---|
| .035 to .050 | 52 | 9.3 (7.1 to 11.0) | 4.6 |
| .050 to .065 | 58 | 9.6 (8.0 to 11.1) | 6.1 |
| .065 to .090 | 67 | 10.8 (8.6 to 12.3) | 6.8 |
| .090 to .140 | 53 | 13.0 (11.0 to 16.2) | 8.6 |

The higher the column, the more of it is smoke aloft. Limits: the two stations are about 200 km apart, 410 m apart in height, and the filters run 24 hours. This is a ratio, not a lidar profile. The lane air-distance reached 9 to 13 Mm-1 at AOD .05 separately.

**Winter inversions, own case**

| Quantity | Value | Source |
|---|---|---|
| Aerosol layer top in cold-air pools | 1,861 m above sea level, sd 135; about 560 m over the floor; nearly constant all winter | ceilometer, 2010 to 2011 [5] |
| Midday reports below 16 km, no rain or snow | Jan 31%, Feb 8%, Dec 27%; Jun .6%, Jul 1.4% | SLC airport, 2012 to 2024 [6] |
| Visibility on hazy winter days, daily midday median | 9.7 km (p10 2.4, p90 14.5), 298 of 1,134 days | [6] |
| Extinction then | about 300 Mm-1 (3 / visibility) | derived |

These include city smoke. I found no measurement of an inversion without a city. The nearest is Great Basin NP in winter (above), which is not a basin floor.

## Transmittance, red / green / blue (630 / 550 / 445 nm), level path at 1.3 km

| Air | Mm-1 aerosol | 2 km | 5 km | 10 km | 20 km | 50 km | 100 km |
|---|---|---|---|---|---|---|---|
| no aerosol | 0 | .99/.98/.95 | .97/.95/.89 | .94/.91/.79 | .89/.82/.62 | .75/.61/.31 | .57/.37/.09 |
| **natural, clean day (AOD .05)** | 9.5 | .97/.96/.93 | .93/.91/.84 | .87/.82/.70 | .76/.68/.49 | .50/.38/.17 | .25/.14/.03 |
| natural, median summer | 11.4 | .97/.96/.93 | .93/.90/.83 | .86/.81/.68 | .74/.65/.47 | .46/.35/.15 | .22/.12/.02 |
| natural, hazy p90 (smoke, exponent 1.5) | 21.9 | .95/.94/.90 | .89/.85/.76 | .79/.73/.58 | .62/.53/.34 | .31/.20/.07 | .09/.04/.00 |
| near the city, median summer | 21.3 | .95/.94/.90 | .89/.86/.77 | .79/.73/.60 | .62/.54/.36 | .30/.21/.08 | .09/.04/.01 |
| near the city, hazy p90 | 33.8 | .93/.92/.87 | .84/.80/.71 | .71/.65/.51 | .50/.42/.26 | .18/.11/.03 | .03/.01/.00 |
| city inversion, hazy day | 300 | .60/.54/.44 | .27/.21/.13 | .08/.05/.02 | .01/0/0 | 0 | 0 |
| **engine, AOD .05 (default)** | 19.6 | .96/.94/.91 | .89/.86/.78 | .80/.74/.61 | .64/.55/.38 | .33/.23/.09 | .11/.05/.01 |
| engine, AOD .11 (vv001) | 43.2 | .92/.90/.85 | .81/.77/.67 | .66/.59/.45 | .43/.35/.21 | .12/.07/.02 | .01/0/0 |

Beer-Lambert, Rayleigh 5.7 / 9.9 / 23.6, exponent 1.2 unless noted, the engine's own OPAC ratio in its rows. A path that climbs to a ridge is a little clearer.

## The photo days

| View | PM2.5 that day, county monitors | Ground aerosol from it | Engine now |
|---|---|---|---|
| vv001, 2015-07-05 | 8.6 to 14.9, middle about 9.7 (day after fireworks) | about 37 | 43 |
| vv009, 2016-07-06 | 4.4 to 7.7, middle about 6.1 | about 24 | 29.5 |
| vv014, 2008-06-11 | 1.8 to 2.6 at three sites, 8.9 at one | about 12 | 27.5 |

From 3.3 m2/g and 4 to 5 for coarse dust; daily means, so plus or minus a third. For vv014, Great Basin NP read 5.6 the same day, and camera-optics-0012 had fitted AOD .02 to this photo before it was replaced by the reanalysis value.

## Check in photos (own measurement)

Pixel boxes x0,y0,x1,y1 in the photo; the engine picture is `/data/stw/swarm/current` (23:36) at the same pose. Dark is the darkest 15% of a box, bright the brightest 15%, linear light through the DoRF curve, divided by clear sky just above the ridge so exposure and white balance drop out. Lab uses the engine's sky. Air light is from libRadtran for each view, sun and distance.

| Box, km | dark Lab photo | dark Lab engine | bright Lab photo | bright Lab engine |
|---|---|---|---|---|
| vv001 250,640,380,820, 12.7 | 42, -1, -8 | 42, -2, -10 | 49, 2, -2 | 47, 1, -6 |
| vv001 620,290,740,400, 14.2 | 43, 0, -9 | 44, -1, -10 | 51, 2, -3 | 53, 1, -3 |
| vv001 1590,170,1690,300, 15.6 | 43, -1, -12 | 45, -1, -10 | 51, 2, -3 | 54, 1, -3 |
| vv009 1560,40,1690,170, 9.7 | 45, -3, -7 | 39, -2, -8 | 49, -3, -4 | 49, -2, -2 |
| vv009 870,90,1000,190, 13.2 | 49, -4, -8 | 44, -2, -7 | 63, -5, 0 | 56, 0, 0 |
| vv009 170,140,235,156, 22.3 | 49, -3, -11 | 47, -2, -10 | 51, -3, -11 | 51, -2, -7 |

- **vv001, the air is right.** Dark b* agrees within 2. With the 37 Mm-1 case it becomes -8, -8, -8. With natural clean air it would be -1 to -3, so the photo day really was that hazy.
- **vv001, own colour.** Bright minus dark is free of air light. In green the photo has .52 to 1.31 of the engine's (median .68), in red .67 to 1.44 (median .88), in blue .28 to .97 (median .47). Blue over red of that difference is .09 to .15 in the photo and .18 to .23 in ours (with gravel as the white reference the gap shrinks to about .8). Our rock stands out too much and is too grey.
- **vv009, the veil is not air.** Darkest pixels over sky are .62/.59/.51 at 9.7 km and .70/.72/.70 at 22.3 km. Air gives .31/.30/.39, then .58/.57/.68: bluer, and nearly double at the far ridge. A veil that is strongest in red and hardly grows with distance sits at the camera (window or lens). Bright minus dark is immune to it: at 13 to 15 km the photo has 1.3 to 1.6 times our green and blue, so the granite is whiter and brighter.
- **vv014.** Less haze (12 instead of 27.5) cuts the air light by 22% and moves the shaded slopes about 3 units of b* towards yellow. The gap is 10 or more, so the camera's dark end still owns most of it (scout-skylight's finding stands).
- **The planned distance test did not work.** The ratio of differences between two distances scatters from .8 to 1.3 at vv001 over 3 km, where air predicts about .9; at vv009 it rises with distance because the far rock is brighter granite. These photos cannot give extinction by that route. The verdicts above use dark levels, colour and same-box comparison.

## Engine now
- `layers/atmosphere/src/params.rs:183`: ground extinction 32.2 Mm-1 at AOD .082; `:19` default .050; `:217` scales the ground and the column together. Exponent 1.21, fine.
- `layers/atmosphere/src/profile_table.rs:14`: aerosol falls to 11% at 3 km. This is the wrong part.
- `bench/mountains/views.json:270, 558, 594`: .075, .11, .07.
- `layers/weather/src/air.rs:27, 459` (swarm/weather 47e8e217): lid 330 m; up to 170 Mm-1 at the floor at haze 1 (`shaders/air.slang:80`), VR 20 km.
- `swarm/haze-b2` (43ee67b7) already spreads the same column over a deeper layer and tests 9 to 13 Mm-1 in the afternoon. That agrees with this page.

## Not found
A lidar extinction profile for a clean summer day here; transmissometer data; an AERONET site in the city; natural inversion haze; solved poses for the other valley photos, so they were not used. `refs/aerial-wasatch` holds only a search log, no photos.

## Sources
[1] [AERONET V3 level 2, NEON_ONAQ](https://aeronet.gsfc.nasa.gov/). [2] [NASA POWER daily AOD_55](https://power.larc.nasa.gov/). [3] [IMPROVE RHR 2025 daily budgets](https://vista.cira.colostate.edu/Improve/rhr-summary-data/). [4] [EPA AQS daily PM2.5](https://aqs.epa.gov/aqsweb/airdata/download_files.html). [5] [Young 2013, University of Utah thesis, abstract page and section 5.8](https://collections.lib.utah.edu/ark:/87278/s6cv7rxd). [6] [Iowa State ASOS archive, SLC](https://mesonet.agron.iastate.edu/request/download.phtml).
