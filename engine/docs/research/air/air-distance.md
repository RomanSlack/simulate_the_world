# Haze by distance: what the air near Salt Lake does to a far ridge

2026-12-25, lane air-distance. **Measured** = from station data, computed by us. **Engine** = `stw_atmosphere::model` on the CPU
(`cargo test -p stw-atmosphere --test distance -- --nocapture` prints every number below). Decision: ADR 0301.

## 1. Ground haze on a clean summer day (measured)

Aerosol extinction at 550 nm (total less Rayleigh, 1/Mm) in June and July 2015 to 2025, only on days when the sky column at
AERONET NEON_ONAQ (40.18 N 112.45 W) was AOD550 0.04 to 0.06, mean 0.050 (the engine's value, ADR 0021). 42 to 45 days per site.

| IMPROVE site | height (m) | p25 | p50 | p75 | engine before | engine now |
|---|---|---|---|---|---|---|
| Zion ZICA1 | 1,215 | 10.7 | 12.3 | 14.5 | 19.6 | 10.7 |
| Canyonlands CANY1 | 1,798 | 7.6 | 8.8 | 9.8 | 19.0 | 10.3 |
| Jarbidge JARB1 | 1,869 | 9.6 | 12.6 | 16.4 | 18.9 | 10.3 |
| Capitol Reef CAPI1 | 1,896 | 9.4 | 10.5 | 12.1 | 18.9 | 10.3 |
| Great Basin GRBA1 | 2,066 | 8.1 | 10.1 | 11.6 | 18.7 | 10.2 |
| Mesa Verde MEVE1 | 2,172 | 7.8 | 9.4 | 11.4 | 18.6 | 10.1 |
| Bryce Canyon BRCA1 | 2,481 | 9.0 | 10.5 | 12.5 | 15.1 | 9.9 |

- Median of the sites 10.5; column over ground extinction 4.8 km. December to February (AOD 0.015 to 0.03): 4.3 and 5.3 km, so
  one shape serves both seasons outside the valley's own inversions (`air-inversion`).
- No fall with height from 1.2 to 2.5 km: the haze is stirred deep. OPAC's profile ends its haze layer between 1 and 2 km.
- Lone Peak LOPE1 (1,768 m, beside the city, 1993 to 2001, all June and July days): 14.0 / 16.9 / 21.3 / 26.4 / 30.8 (p10 to p90).
  The old floor value was that of the city's edge, not of natural air. A photo from the valley may be hazier than the engine now.
- Visual range on a level path (3.912 / extinction, 550 nm): 132 km before, 189 km now (Rayleigh 10.0 at 1,300 m).

## 2. Contrast to the horizon sky (required range, and engine)

(L - L_sky) / L_sky for red / green / blue; level path at the valley floor, view 265 deg, 2012-06-25 21:00 UTC (sun 64.4 deg), slope
35 deg facing the eye. Reflectance from `measured-optics.md`: Douglas fir canopy 0.031/0.030/0.018, grey quartzite 0.377/0.330/0.281.
Required = the engine's march with the lowest and highest site median (8.8 and 12.6) at the floor.

| km | forest, required | forest, engine now | before | rock, required | rock, engine now | before |
|---|---|---|---|---|---|---|
| 1 | -.92/-.93/-.94 to -.92/-.93/-.93 | -.92/-.93/-.94 | -.91/-.92/-.93 | -.18/-.39/-.50 to -.19/-.38/-.49 | -.18/-.39/-.49 | -.19/-.37/-.47 |
| 3 | -.90/-.90/-.88 to -.89/-.89/-.87 | -.89/-.89/-.87 | -.88/-.87/-.84 | -.18/-.38/-.47 to -.18/-.37/-.45 | -.18/-.37/-.46 | -.18/-.35/-.43 |
| 5 | -.87/-.86/-.82 to -.86/-.85/-.80 | -.87/-.86/-.81 | -.84/-.82/-.77 | -.17/-.37/-.44 to -.18/-.35/-.42 | -.18/-.36/-.43 | -.18/-.33/-.40 |
| 10 | -.82/-.79/-.69 to -.80/-.76/-.67 | -.81/-.78/-.68 | -.76/-.72/-.62 | -.16/-.34/-.37 to -.17/-.32/-.35 | -.17/-.33/-.36 | -.16/-.30/-.32 |
| 20 | -.72/-.66/-.50 to -.68/-.62/-.46 | -.70/-.64/-.48 | -.62/-.55/-.39 | -.14/-.29/-.27 to -.15/-.26/-.25 | -.15/-.28/-.26 | -.14/-.24/-.21 |
| 40 | -.55/-.46/-.26 to -.50/-.41/-.22 | -.52/-.43/-.24 | -.41/-.32/-.16 | -.11/-.20/-.14 to -.11/-.18/-.12 | -.11/-.19/-.13 | -.10/-.15/-.09 |
| 80 | -.32/-.23/-.07 to -.26/-.18/-.05 | -.29/-.20/-.06 | -.17/-.11/-.03 | -.06/-.10/-.04 to -.06/-.08/-.03 | -.06/-.09/-.04 | -.05/-.06/-.02 |

A sunlit quartzite face under a high sun is darker than the horizon sky in every channel, least in red: far rock reads warm on a pale sky.

From the valley stand (40.7012 N 111.8588 W; peak positions and heights from memory, not checked against the terrain), transmittance:

| Range | km | before R/G/B | now R/G/B | forest now | rock now |
|---|---|---|---|---|---|
| Mount Olympus | 8.9 | .83/.79/.67 | .88/.84/.73 | -.52/-.60/-.64 | 1.82/.61/-.07 |
| Oquirrh, Farnsworth Peak | 29 | .55/.45/.27 | .66/.56/.36 | -.52/-.49/-.36 | .08/-.16/-.20 |
| Oquirrh, Flat Top | 46 | .43/.32/.15 | .53/.41/.21 | -.40/-.36/-.21 | -.03/-.16/-.13 |
| Stansbury, Deseret Peak | 70 | .28/.18/.06 | .38/.26/.09 | -.29/-.23/-.10 | -.02/-.10/-.06 |

## 3. Consistency

- **A far black object ends at the sky:** contrast at the end of the air under 0.0001 in the CPU model (0, 1 and 3 deg up, three azimuths).
- **Transmittance and in-scatter:** an object as bright as the sky behind it drifts by at most 2% on a level path and 4% (red, 80 km) at 1 deg.
  Of this the delta-M split (in-scatter keeps light scattered by under 10 deg, transmittance loses it, ADR 0016) is the level-path part.
- **One haze for all passes (read, not measured):** `atmosphere.composite` applies it by depth to everything opaque: terrain, trees, grass,
  shrubs, wetland, water. `clouds.reconstruct` calls the same functions. Two places do not:
  `lakes.slang` `mirror_land` fades mirrored land with its own grey haze, 60 km to 1/e (engine now: 67 / 48 / 27 km in red, green, blue), and
  `screen_reflection` reads the scene before the composite, so a mirrored range has no air at all. Under 2% within 1 km (alpine
  lakes); 30 to 50% for a range 20 km behind a valley lake. Sent to `view-lake`.

## Independent check and photo views

`scout-haze` (docs/research/valley-haze.md on its branch) reached the same result alone: 9.5 1/Mm at Great Basin NP for AOD .05, against 19.6
in the engine, effective height 4.6 to 6.1 km. Its ground values for the photo days, 12 / 24 / 37 1/Mm (vv014 / vv009 / vv001, plus or minus a
third, from city monitors), need `--aod` .056 / .113 / .174 with the stirred profile. At today's flags (.07 / .075 / .11) the engine now gives
14.9 / 16.0 / 23.5: vv014 comes closer (before 27.5), vv009 and vv001 become clearer than their day. Those two days had city haze near the ground.

## Limits

IMPROVE values are 24 h means with monthly mean humidity and leave out dust above 10 um; the sites are roughly 100 to 450 km from ONAQ.
Spectral shape is the preset's (Angstrom 1.2; ONAQ June and July median 1.22). No path was checked with a transmissometer.

## Sources

- IMPROVE, Regional Haze Rule daily file `SIA_daily_budgets_8_26.csv` (CIRA, vista.cira.colostate.edu, RHR_2025), field `ABext`.
- Site heights: Hand, IMPROVE Data User Guide 2023 (version 2), improvevisibility.org.
- AERONET NEON_ONAQ version 3 level 2.0 daily means (`$STW_DATA/refs/valley-view/aeronet_NEON_ONAQ_daily_l2.csv`).
