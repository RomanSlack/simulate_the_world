# Winter light: 15 January, snow on valley and mountains, clear sky

Lane season-winter, 2026-12-25. Views: Valley View stand and olympus-air at 09:00, 12:30, 16:30 MST
(`bench/season_winter.sh`). Snow field of 2013-01-15 (15 cm at the airport, GHCN), three days after a
storm. No field exists for January 2027 and `--snow` stops with an error for that date; the sun
stands within 0.1 deg of 2027. AOD 0.031 (AERONET NEON_ONAQ January median, from season-spring).
*Run*, *read* and *estimated* are marked.

## Measured sky light over snow (run)

NOAA SOLRAD station Salt Lake City (40.77 N, 111.95 W, broadband), 1,051 days from 20 December to 5
February, 2005 to 2026; snow depth from GHCN USW00024127. Clear 24 minute windows in clean air. The
diffuse light with 8 cm of snow or more against bare ground at the same direct beam, and the land
reflectance libRadtran 2.0.6 (DISORT, kato2, AOD 0.03) needs for it:

| Sun | Cases bare / snow (days) | Diffuse, snow over bare [90%] | Land reflectance [90%] |
|---|---|---|---|
| 10.3 deg | 21 / 17 (14) | 1.13 [1.10, 1.16] | 0.59 [0.48, 0.68] |
| 15 deg | 30 / 19 (15) | 1.19 [1.15, 1.22] | 0.62 [0.54, 0.69] |
| 20 deg | 120 / 30 (23) | 1.23 [1.20, 1.28] | 0.62 [0.56, 0.71] |
| 28.2 deg | 66 / 9 (7) | 1.26 [1.24, 1.31] | 0.55 [0.52, 0.63] |

In hazier air the gain disappears in the scatter (all cases together: 1.07 to 1.16).

## The engine's sky follows the snow (ADR 0016)

- *Read*: `Engine::ground_albedo` mixes the snow field into the land's albedo over a 20 km disc, and
  `sky.slang`, the aerial perspective and the clouds' light from below all use it.
- *Run* (the same sum over the field, Python): 0.86 at the stand, 0.85 at olympus-air, against 0.12
  without snow. At the SOLRAD station it gives 0.78, the measurement asks for 0.55 to 0.62.
- Fix: `LAND_SNOW_SHARE` 0.72 on the regional snow cover inside the Utah box (0.65 at the stand). Without it
  the sky was about 6% too bright in broadband diffuse, up to 13% in blue (libRadtran, 0.85 against 0.6).
  The city darkens the measurement and our world has none: how much of the gap is ours is not known.

| Diffuse / direct on level ground, green | Engine (run) | libRadtran at 0.87 (run) |
|---|---|---|
| sun 10.3 deg | 0.566 | 0.563 |
| sun 28.3 deg | 0.238 | 0.234 (0.75 to 0.87 extrapolated) |

## Light from the snow onto trunks and rock

- *Read*: trunks, leaves, needles near the camera take it (`ground_bounce`, 0.81 to 0.86 as soon as
  snow lies). Rock walls and bare ground did not: `sky_term_factor` knows only land above the horizon.
- *Calculated*, open cliff turned from the sun at 28 deg: 1.17 times the sky's light on level ground
  (half the sky, and snow of 0.65 of which the cliff's own shadow leaves a quarter in the sun). The
  engine gave 0.6. `swarm/hour-sum` (ADR 0300) fixes this for all seasons and reads the same regional
  reflectance; the first version here was withdrawn in its favour.
- Here only: in snow, land above a cliff's horizon reflects 0.55 instead of the cliff's own colour
  (`sky_term_factor`).

## Exposure (measured)

EXIF of 21 photographs from Wikimedia Commons with sunlit snow in frame, picked by eye from 75 daylight
hits of 15 searches:

| | EV100 | Sunlit snow, linear (1 = white) |
|---|---|---|
| 21 photographs, p10 / median / p90 | 14.6 / 15.3 / 15.6 | 0.30 / 0.57 / 0.86 |
| Closest: Provo, snowfield and Wasatch front, 2009-01-03 12:30, sun 27 deg, four frames, no compensation | 14.9 to 15.3 | 0.71 to 0.75 |
| Engine before, stand, 12:30 | 16.4 | 0.35 to 0.39 |
| Engine before, olympus-air, 12:30 | 15.4 | 0.71 |
| Engine now, stand, 12:30 | 15.4 | 0.75 |

Level snow under the engine's midday light (59,000 lx, reflectance 0.86) is 16,000 cd/m2, EV 17.0 for a
reflected meter, so photographs hold it 1.7 to 2.1 stops over the meter's grey. `snow_metered`
(camera-optics) keeps the reading 1.7 stops under the snow by day. Snow in Provo's shade reads red to blue
0.39 to 0.65 (bluest tenth). The Provo snow itself is slightly blue (b/g 1.10), the engine's is not (0.97).

## Sun and shade

Sun height 10.4 deg at 09:00 (azimuth 130), 28.3 at 12:30 (178), 8.0 at 16:30 (233); highest 28.3. So a
north slope steeper than 28 deg gets no sun all day, before any cast shadow. *Read*, not run here: lane
light's comparison of the shadow maps with a ray cast (lighting-gi-0016).
