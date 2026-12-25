# Measured light ratios: sun, sky, cloud shade, plants, snow

Lane `scout-lightratio`, 2026-12-25. Engine numbers: base 40c8a450 unless marked. Nothing was rendered for this page.

**What the engine should change**
1. Ground in the shade of fair-weather cumulus needs about 1.6 times the sky light it gets: shade over sunlit ground is 0.27 measured, 0.17 in the engine. The clouds are drawn too dark from below; the step from sky to ground is right (shade-truth). Fix `cl_light`, not the ground or the camera.
2. Leave the clear sky alone. Its ratios and colours match the reference; a warmer sun or a bluer sky by hand would be wrong.
3. Under 5 degrees of sun, level ground has almost no shadow contrast (2.2 to 1 at 10 degrees, 1.4 at 5, 1.06 at 2, valley floor). Contrast belongs on faces turned to the sun.
4. Snow light must reach far conifers too: over open sunlit snow a tree's shaded side gets about 2.9 times what it gets over bare ground.
5. Do not set shade levels from sRGB-decoded photos: they show open shade about 1.5 times too dark (section 6).

Marks: **M** measured by the source or by me from station data. **P** measured by me in a photo. **C** calculated with libRadtran 2.0.6 (DISORT, 380 to 780 nm, OPAC continental clean, AOD 0.082 at 1,300 m). Brackets hold the 10 and 90% values unless said otherwise.

## 1. Clear sky, level ground: beam over sky light

C, ground albedo 0.2, Rec.709 channels. Read "R / G / B, luminance".

| Sun | 1,300 m | 2,500 m | Sky share of the light, 1,300 / 2,500 m |
|---|---|---|---|
| 60 | 9.6 / 6.2 / 3.4, 6.4 | 15.1 / 9.4 / 4.8, 9.7 | 0.14 / 0.09 |
| 40 | 7.5 / 4.8 / 2.5, 4.9 | 11.9 / 7.2 / 3.6, 7.5 | 0.17 / 0.12 |
| 30 | 6.0 / 3.8 / 1.9, 3.9 | 9.6 / 5.8 / 2.8, 6.0 | 0.20 / 0.14 |
| 20 | 4.3 / 2.5 / 1.2, 2.7 | 6.9 / 4.0 / 1.8, 4.2 | 0.27 / 0.19 |
| 10 | 2.1 / 1.1 / 0.41, 1.2 | 3.5 / 1.9 / 0.71, 2.0 | 0.46 / 0.34 |
| 5 | 0.83 / 0.35 / 0.08, 0.41 | 1.6 / 0.70 / 0.19, 0.78 | 0.71 / 0.56 |
| 2 | 0.16 / 0.04 / 0, 0.06 | 0.44 / 0.14 / 0.01, 0.18 | 0.94 / 0.85 |

At 2,500 m the lowest 1.2 km of air and aerosol was cut away. No measured data in three colours were found for these heights. The check is broadband (M, [NOAA RadFlux](https://gml.noaa.gov/aftp/data/radiation/surfrad/RadFlux/) clear minutes; broadband has less sky than visible light because the infrared sky is dark):

| Sun | Desert Rock NV, 1,007 m | Boulder CO, 1,689 m | [Mauna Loa](https://gml.noaa.gov/aftp/data/radiation/baseline/RadFlux/mlo/), 3,397 m |
|---|---|---|---|
| 60 | 8.7 [6.9 11.5] | 9.1 [6.2 11.6] | 17.2 [13.6 19.3] |
| 30 | 6.6 [4.5 8.3] | 6.0 [4.0 8.0] | 12.0 [10.0 13.7] |
| 15 | 3.7 [2.4 4.7] | 3.3 [2.2 4.5] | 6.7 [5.6 7.8] |

Days: 303 (2022, 2023), 611 (2021 to 2024, May to Sept), 369 (2017 to 2019). The spread is haze and smoke.

**Engine:** direct within 0.3% and diffuse within 2% of libRadtran at 64 degrees (atmosphere README, line 204). Open: light-audit logged a ratio of 3.1 in green at 37.3 degrees, where the clean model gives 4.5. The audit does not say whether that view had clouds; with clouds 3.1 is normal.

## 2. Shade of a fair-weather cumulus

M, from Boulder minutes: beam under 3% of clear sky, shadow at most 15 minutes long, full sun in over half of the hour around it. "Sunlit" is the clear beam plus the sky light of sunlit minutes nearby.

| Ratio | Sun 30 to 45 | 45 to 60 | 60 to 75 | Engine |
|---|---|---|---|---|
| Shade / sunlit, broadband | 0.23 [0.17 0.32] | 0.23 [0.17 0.33] | 0.24 [0.16 0.32] | |
| Shade / sunlit, visible (PAR sensor) | 0.26 [0.19 0.36] | 0.26 [0.19 0.36] | 0.27 [0.18 0.36] | 0.17 (e_sun 156, e_sky 29, sun 64); 0.14 at e_sky 22.5 |
| Sky light in shade / clear-day sky light | 2.1 [1.2 3.1] | 2.2 [1.6 3.8] | 2.8 [1.7 3.9] | about 1.0 to 1.3 (22.5 to 29 against 22 clear) |
| Solid overcast / clear global | 0.17 [0.06 0.34] | 0.16 [0.05 0.35] | 0.17 [0.05 0.36] | not read |
| Shade minutes used | 258 | 321 | 394 | |

- **Second source, simulated:** [He et al. 2024](https://doi.org/10.5194/acp-24-11391-2024), table 2, sun at 55 degrees: 294 in shadow, 1,076 in the clear, so 0.27; 0.26 to 0.31 over seven variants.
- **Third, by shade-truth:** path tracing the engine's own cloud field gives 0.27.
- **One measured case:** [Mol et al. 2024](https://doi.org/10.1002/qj.4712), Germany, 27 June 2021: 170 W/m2 in a cumulus shadow, 144 modelled for the clear sky alone. The paper (p. 9) finds that model 25 to 34% too high in clear-sky diffuse light at three of four test moments, so the clear sky alone gave nearer 107 to 115 (calculated) and the shadow had about 1.5 times its light, not 1.2. The shadow was bluer than sunlit ground: blue-green over red up 30%, about 60% after their sensor correction.
- **Few clouds** (sun over 80% of the hour, sun 55 to 75): shade / sunlit 0.19 [0.13 0.25], sky light 1.9 times clear. Desert Rock agrees: 0.22 to 0.29 in visible light.
- **Shade under fair-weather cumulus is usually brighter than overcast**, by about 1.5 times at the median.
- **Sky over shaded ground:** the cosine-weighted mean radiance of the dome over that of shaded level ground is exactly 1 / albedo. For grass at 0.06 to 0.10 that is 10 to 17 times, 3.3 to 4.1 stops. With shade-truth's traced clouds (20 to 47 W/m2/sr, 43 W/m2 on the ground) and grass at 0.08, single clouds are 18 to 43 times brighter than the grass.

## 3. Light under and inside plants

| Place | Share of open light | Source |
|---|---|---|
| Gambel oak, ground, 2,700 m, New Mexico | midday 425 of 2,100 umol, 20%; daily mean 125 of 835, 15% | M, two days, month not given, [paper](https://www.scirp.org/journal/paperinformation?paperid=73590) |
| Trembling aspen, Quebec, above the understory / at the floor | 9.6% / 1.7% | M, [Aubin et al. 2000](https://chaireafd.uqat.ca/publication/articlePDF/CanJForRes2000_30(1)_168-177.pdf), fig. 1 |
| Closed conifer / open conifer, same study | 7.1% / 2.5%; 38.7% / 0.8% (dense shrubs below) | same |
| Red spruce and balsam fir, Great Smoky Mts | sky 6.1% (range 2.3 to 9.0), sun 4.4% (0.9 to 10.5) | from fisheye photos, light through leaves left out, [Canham et al. 1990](https://andrewsforest.oregonstate.edu/sites/default/files/lter/pubs/pdf/pub1134.pdf), table 2 |
| Douglas-fir and hemlock, five stands | 3.2 to 8.1% | M, [Parker et al.](https://andrewsforest.oregonstate.edu/sites/default/files/lter/pubs/pdf/pub3466.pdf) |
| 16 stands, Finland and Czechia | stand means 1 to 51% over all wavelengths; single spots in red from almost 0 to 1 | M, [Hovi and Rautiainen 2020](https://acris.aalto.fi/ws/portalfiles/portal/52643103/Hovi_Rautiainen2020_Article_SpectralCompositionOfShortwave.pdf) |

- **Colour, open stands:** read off figure 1 of Hovi, about 10% accurate. In shaded spots under birch (LAI 1.5) the share falls from about 0.15 in blue to 0.12 in green and 0.07 in red. Shade there is blue-green, because what comes in is sky. Under pine it falls from blue to red with no green bump. Sun spots are the reverse: less blue than open light.
- **Colour, dense stands:** the visible share is flat at 1 to 2%, with a very small green bump. Only the infrared rises, which no eye sees. Strong yellow-green shade is not supported by these stands; single backlit leaves are another matter.
- **Dense Sitka spruce** ([Dengel et al. 2015](https://doi.org/10.5194/bg-12-4195-2015), LAI 5.2): under a clear sky the light inside loses blue strongly, under cloud only slightly. Extinction 0.79 to 0.81 in cloudy light. So the colour depends on density: open stands bluish, dense ones not.
- **Engine:** sky on ground under a stand is `exp(-1.6 la)`, la = -ln(1 - cover) (`stand.slang` line 226): 2.5% at cover 0.9, 15% at 0.7, on level ground. That is inside the measured range. Light at the floor of near oak and aspen was not read. Grass: gi's own ray tracing gives soil 0.32 to 0.73 of the sky; I found no measured value I could read, so nothing here confirms it.

## 4. Sun and sky by height

C, 1,300 m, ground albedo 0.2. x, y and colour temperature of the light on level ground; colour temperatures of the sky lie off the daylight curve and are only labels.

| Sun | Sun x, y, K | Sky x, y, K | Both, K | Sun R/G, B/G | Shadow length | Blur at the tip | Sunlit / shade on level ground, 1,300 / 2,500 m |
|---|---|---|---|---|---|---|---|
| 60 | .336 .347 5,370 | .268 .279 12,000 | 5,860 | 1.17, 0.84 | 0.58 h | 0.01 h | 7.4 / 10.7 |
| 30 | .345 .356 5,040 | .270 .282 11,600 | 5,780 | 1.22, 0.76 | 1.7 h | 0.04 h | 4.9 / 7.0 |
| 20 | .354 .365 4,730 | .271 .285 11,100 | 5,730 | 1.27, 0.69 | 2.7 h | 0.08 h | 3.7 / 5.2 |
| 10 | .383 .387 4,010 | .276 .293 10,100 | 5,750 | 1.45, 0.51 | 5.7 h | 0.31 h | 2.2 / 3.0 |
| 5 | .432 .414 3,170 | .283 .301 9,100 | 6,270 | 1.88, 0.28 | 11.4 h | 1.2 h | 1.4 / 1.8 |
| 2 | .514 .425 2,170 | .287 .303 8,700 | 7,830 | 3.26, 0.02 | 28.6 h | 7.9 h | 1.06 / 1.2 |

- h is the height of the object; lengths and blur are geometry for a sun disc of 0.53 degrees. Under 5 degrees the sky part is less certain (flat-layer solver). At 0 degrees the beam on level ground is zero: no shadow, only sky.
- The light on level ground stays near 5,800 K from 60 to 10 degrees, then turns **bluer**. Gold is on faces turned to the sun and in the shadows' contrast in red: at 5 degrees sunlit / shade is 1.8 in red and 1.08 in blue.
- **Engine:** sun red over green within 0.97 to 1.004 of libRadtran above 1.9 degrees, sky colour within 0.008 u'v' (atmosphere README). At 6.2 degrees one-light logged 46 and 7.5 W/m2 in green with clouds: ratio 0.66, model 0.52 clear.

## 5. Snow under objects

| Quantity | Snow | Bare or dry ground | Source |
|---|---|---|---|
| Albedo, broadband | Boulder 0.72 [0.64 0.77], Fort Peck MT 0.69 [0.63 0.76] | 0.21, 0.18 | M, NOAA RadFlux, clear minutes, Jan, Feb and Dec 2022 and 2023, sun over 17 degrees; snow is albedo over 0.6 |
| Light coming up / sky light coming down | 5.0 [4.0 5.6], 3.7 [3.2 4.1] | 1.8, 1.2 | same |
| Tree side away from the sun, sun 30, share of level light | 0.49 | 0.17 | C, even sky, albedo 0.8 and 0.2, 2,500 m |
| Clear sky brightened by snow around (albedo 0.8 against 0.2) | 1.5 at sun 60, 1.24 at 20, 1.08 at 5 | 1 | C, 2,500 m |

**Engine:** near trees use snow of 0.81, 0.84, 0.86 lit by full sun and sky (`shoots.slang` 370, `leaves.slang` 277): right in the open, too bright inside a stand, where the snow itself is shaded. Mapped far crowns use the snow-free June albedo (`stand.slang` 1082, found by cause-snowtrees). The sky does get the snow's albedo (`engine.rs` 1574).

## 6. The same ratios in photos, and what a camera curve does to them

P. Boxes are x0, y0, x1, y1. Three decodings: plain sRGB, the median camera curve in our DoRF table, and all 201 curves there (film included) as 10 to 90%.

| Photo and boxes | Expected | sRGB | Median curve | 201 curves |
|---|---|---|---|---|
| Shade / sun on snow, `winter/wasatch_valley_2006-01-20.jpg`, 14:12, sun 25.5; 150,1268,700,1305 and 150,1210,520,1255 | about 0.27 (C) | 0.18 | 0.24 | 0.15 to 0.44 |
| Same shadow on concrete, 1050,1300,1480,1335 and 1050,1375,1480,1430 | about 0.27 | 0.11 | 0.23 | 0.13 to 0.49 |
| Visible sky / cloud-shaded steppe, `valley-view/clouds/selected/c40291353.jpg`; 0,200,1280,560 and 0,640,560,960 | 7 to 10 for albedo 0.10 to 0.15 | 10.9 | 6.2 | 2.6 to 11.7 |
| Its bright cloud and its dark base / same steppe; 330,240,440,300 and 650,430,1000,465 | none | 17 and 4.5 | 10 and 2.9 | 3.6 to 20 and 1.7 to 4.2 |

- A JPEG without its curve gives a light ratio only to about a factor of 1.7 either way. It can rule out big errors; it cannot tell 0.17 from 0.27.
- One shadow over two materials gives two answers (0.18 and 0.11), so the error depends on tone. Compare engine and photo at the same display level, through the same curve.
- Colour is exaggerated too: blue over red of the snow shadow against sunlit snow reads 4.5 in sRGB, 2.8 is calculated.
- The sun height is calculated from the EXIF time, taken as MST.

**Not found:** measured red, green and blue sky shares at 1,300 or 2,500 m; measured light at the base of grass; colour under Gambel oak or aspen. Endler 1993, the standard paper on forest light colour, is behind a paywall and not used.
