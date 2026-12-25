# Constants that decide the look: camera-optics, celestial, lighting-gi

Lane src-camera, 2026-12-25. Lines are those of commit 6d547165; `app` = `apps/stw/src/engine.rs`, where the layer's number is set there. No engine value was changed.
A number with a source mark was read in that source. (calc) = my arithmetic from it, run on pod 5. Numbers from another lane name the lane; I did not rerun them. No picture was rendered: the last column is reasoning.
Not repeated here: tests of the ADRs (lane hold-camera, `camera-optics/src/contract_tests.rs`), light by hour (`docs/research/light/hour-*.md`), haze (lane src-air).
"Named" = does code or README name a source: yes, no, or "unv." (says itself that it is unverified or a trial).

## Outside the measured range, worst first (rows 9 to 14: missing terms, weaker evidence, or already with a lane)

| # | What, where | Engine | Named | Measured or standard | Off by | In the picture |
|---|---|---|---|---|---|---|
| 1 | Star twinkle, `celestial_sky.slang:358` (`.016 + .103 air^2`), bands `sky_pass.rs:248` | rms 1.4% overhead, 2.1% at 30 deg up (0.06 s) | unv. | 8% overhead, 23% at 30 deg: Young's formula in [1] for 5 cm, 1,300 m. Below 5 cm it no longer grows [2]. The formula is approximate, and too low at most sites [1] | 6 to 11 times too weak | stars stand almost still; near the horizon they should flicker visibly |
| 2 | Sensor electrons per shown pixel, `pass.rs:226` (`full_well_iso100` 30,000) | 30,000 e- at ISO 100 for a 1920x1080 pixel | no | per sensor pixel: 24,800 (Canon 7D) [3], 32,680 (Nikon D200), 24,500 to 80,000 over 18 cameras [4]. Added up over the photo pixels in one shown pixel: 7D 214,000, D200 158,000 (calc) | 5 to 7 times too few, noise 2.3 to 2.7 times too strong | grain in dusk and shade that a photo at this size does not have. Lane night adds the pixels up (`binning`, 24 MP). Read noise is 3 e- at every ISO; the 7D has 12.1 at ISO 100, 2.7 at 3200 [3] |
| 3 | Default tone curve `StandIn`, `optics.slang:484` (`1.4`) | 5 stops under the meter: 0.0060 of white | unv. | 0.0013 cameras, 0.0003 phones (this repo's fits to raw and JPEG pairs, `pass.rs:182-189`, not an outside source; ratios calc) | at -3 to -6 stops, against our camera curve (`CAMERA_CURVE`): 3 to 5 times too light (3.8, 4.2, 4.7, 3.1); against our phone curve (`PHONE_CURVE`): 7 to 18 times (7.4, 15, 18, 12) (calc from `pass.rs:182-189`) | veiled shadows in every view without `--stand` or `--response`. Right at the meter and above |
| 4 | Night light on the ground, `app:83` `NIGHT_FLOOR` | 0.002 lx | yes | 0.0006 to 0.0009 lx natural starlit; 0.0007 to 0.003 lx rural, clear, with some town light [5] | 2.2 to 3.3 times (1.2 to 1.7 stops) over natural; inside for rural | moonless ground too light against the sky, silhouettes too weak |
| 5 | Airglow colour for the rods, `celestial_sky.slang:287` (`.91, 1.06, .68`) | scotopic over photopic (S/P) 2.10 (calc) | unv. | 0.79 for airglow alone; 1.38 for a whole natural sky [6] | 2.7 times too strong for rods | eye observer: airglow too bright and blue. No effect on the camera |
| 6 | Same for the ground: `NIGHT_FLOOR` is white | S/P 2.38 (calc) | no | 1.38 [6] | 1.7 times | eye observer: adds to row 4 |
| 7 | White balance, `app:1818`: no limits | sun -6.9 deg: blue gain 0.669 (note of lane sky-four-bands, its branch), a light bluer than 10,000 K (0.72, calc) | no | automatic range 3000 to 7000 K (Canon R-series) [7], 3500 to 8000 K (Nikon Z 6/7) [8]: blue gain not below 0.93 or 0.84 (calc) | blue 20 to 28% too low | blue hour turns teal and grey. Night's `awb_gains` stops at 7000 K: inside. It has no limit on the warm side (3000 K) |
| 8 | Light off the ground onto tree crowns, `broadleaf.slang:213` (`.25`; layer trees-broadleaf) | 0.25 / 0.25 / 0.25 | "placeholder" | dry valley soil 0.236 / 0.186 / 0.134, clean cured grass 0.295 / 0.201 / 0.100 (`measured-optics.md`) | blue 1.9 to 2.5 times, green 1.2 to 1.3 times | shaded undersides too blue and light. The near leaves (`leaves.slang:281`) use 0.20 / 0.17 / 0.11: two answers for one tree |
| 9 | Zodiacal light: absent (celestial README, open question 4) | 0 | says so | 27.5% of zenith light, yearly mean at 40 N; airglow 48%, stars 22% [9] = 72 ucd/m2 (calc) | a quarter of the sky missing | no cone in the west after dusk in spring |
| 10 | Rod weight, `optics.slang:310`, `eye.rs:37` (`0.04 / (0.04 + L)`) | 0.29 at 0.1 cd/m2, 0.04 at 1 | yes, Hunt via [10] | 1 - m of CIE 191: 0.51 to 0.55 at 0.1, 0.21 to 0.23 at 1 (calc from [11]); equal near 0.005 | 1.8 to 6 times too low from 0.1 to 1 | full Moon on snow and late dusk keep too much cone colour. CIE 191 fits detection tasks, not looks: a hint, not proof |
| 11 | Cone recovery, `eye.rs:14` (110 s, exponential) | 95% back after 330 s | unv. | not exponential: 50% of the pigment a minute at first, half rate at 20% left [12] = 95% after 155 s (calc) | half recovery 1.2 times, tail 2.1 times too slow | eye opens too slowly in the first minutes after sunlight |
| 12 | Sky on tilted ground, `app.slang:314` (`0.6 + 0.4 n.up`) | wall 0.60, overhang 0.20 of level | no | even sky: 0.50 and 0. The real one has a direction and light from the ground | wall 20% over an even sky, yet about 0.85 of the truth at sun 30 deg and 0.57 at 70 (lane hour-sum, by hand, own shadow taken out) | shaded cliffs too dark at high sun, and flat. Lane hour-sum replaces it with SH9 |
| 13 | Moon: law and colour, `sky_pass.rs:226-230`, `MOON_BV` | full Moon 28% too dark at 1.5 deg phase, blue/red 0.54 | yes, Allen | lane hour-fullmoon: 0.391 lx, blue/red 0.64 | see `light/hour-fullmoon.md` | fixed there. Earthshine is absent; I looked for no number |
| 14 | Glare of the Sun: the camera has none, and the eye's list is empty (`pass.rs:258`, `glare`) | 0 | no | camera lenses scatter 0.13 to 0.88% of a white field [17, 18]; the coded CIE equation sends 14% of a point past 0.27 deg (calc) | missing, not mis-sized, so last | no veil or bright halo around the Sun; shadows near it stay too clean |

## Inside the range

| What, where | Engine | Named | Measured or standard |
|---|---|---|---|
| Meter constant K, `exposure.rs:8` | 12.5 | yes | ISO 2720 recommends 10.6 to 13.4; makers use 12.5 or 14 [13] |
| Saturation 78, lens factor 0.65, `exposure.rs:11-13` | 78 lx s, 0.65 | yes | 78 by ISO 12232 [14]; 0.65 "typical" [13] |
| Orbit exposure, `app:366` | EV100 14.6 | "sunny 16" | 14.55, 14.97 [15] for two photos of the daylit Earth; 15.97 [16] for one of the Sun's reflection on the sea (all calc). A blind review here found 15.3 about a stop too dark |
| Moon glare in the camera, `optics.slang:267` | 0.5% of the light | unv. | veiling glare 0.29 to 0.63% for 6 lenses, 0.88% for a compact [17]; 0.13 and 0.19% for two more [18]. These are black patches in a white field, not the halo of a small source: right size, shape untested |
| Moon glare in the eye, `optics.slang:269` | 14% | yes | integral of the coded CIE equation outside 0.27 deg: 14.1% (calc). Outside 1 deg it gives 7.7%, a straylight review says about 5% for a young eye [19] |
| Airglow, zenith, `sky_pass.rs:60` | 115 ucd/m2 | unv. | 165 nW/m2/sr in V at 100 sfu [9] = 124 ucd/m2 (calc). The 557.7 nm line alone varies from 40 to 750 R [20] |
| Airglow layer | 85 to 95 km | yes | 87 km [9]; about 90 km for 557.7 nm [20] |
| Rod recovery, `eye.rs:17` | 0.24 log10 a minute | yes | 0.24, the same in normal young adults [21] |
| Cone floor over rod floor, `eye.rs:20,27` | 3.7 log10 | no (sum) | cone plateau about 3.7 log10 over the absolute threshold [21] |
| Rod blue, `pass.rs:258` | xy 0.25, 0.25 | yes | ten night paintings: 0.29, 0.28, spread 0.03 each. The authors took 0.25 as the bluest [22]. At the blue edge, and paintings are not vision |
| Acuity, `eye.rs:42` | Larson eq. 15 | yes | same formula, read [23] |
| Light adaptation, `eye.rs:9-11` | 0.1 s cones, 0.4 s rods | yes | same numbers, read [10]. That text cites no measurement for them, and says they are for light adaptation only |
| Sun over the air, `solar.rs:33` | 1,360.8 scale, 1,361.49 W/m2 | yes | 1,360.8 +- 0.5; IAU nominal 1,361 [24]. ASTM E490 (1,366.1 in a search result) is older and 0.3% higher. I could not open its table |

## No source exists, or none found: choices

Factors that stand only because a picture looked better with them, or because someone had to pick one:

- `Look::CINEMATIC` (`pass.rs:98`): exposure +1 stop, power 1.5, saturation 1.5, shoulder 1.5 to 4 stops. Tuned to our own camera's cloud brightness and chroma (`tools/co14_look_tune.py`). `wide`, `balanced`, `field` (`main.rs:784-799`): by eye. AgX itself is a designed curve, not a measured film or sensor.
- Compact lights in the eye's blur, `optics.slang:348-349`: 22% kept sharp, thresholds 0.8 to 2 px and 0.012 to 0.075. ADR 0063 gives no number. It keeps stars visible.
- Star size 0.6 px (`sky_pass.rs:62`): energy is right, size is a choice. Eye highlight knee 0.8 (`pass.rs:383`).
- Meter window 5 to 95% and 0.4 s smoothing (`app:357, 436`); highlight guard 2 stops under the 88 to 98% band (`app:467`, off by default); space cut 0.01 cd/m2 (`app:338`). ISO 2720 fixes the constant, not the weighting. Lane camera measured how far cameras follow the frame (0.75).
- Program f/4, 1/8000 to 1/30 s, ISO 100 to 12,800 (`exposure.rs:62`): plausible camera, decides that night is black below EV100 1.9.
- Display 200 cd/m2, age 25, pigmentation 0.5 (`pass.rs:258`). sRGB assumes 80 cd/m2 [25]. The owner's monitor is not measured. Age 65 would raise the glare from 14 to 21% (calc).
- Bleach margin 2 log10 and rod start 0.6 (`eye.rs:25,31`): the first unverified, the second fitted to Hecht 1937 and says so.
- Airglow light scattered back, `celestial_sky.slang:290` (`.5`): trial value, as the README says.
- Focus speed 0.16 s (`pass.rs:512`), 36 mm sensor: no source found for the speed.
- Near bounce `lighting.local`: reach, thickness 0.25 and 0.012 m, cap 8 x sky (`local.rs:33`, `local_light.slang:180`): by eye, off by default. `foliage_light.slang`: fitted to our own path tracer, not to a photo.
- Bounce off slopes, `app.slang:388`: occluder is a 45 deg wall that sees half the sky (`.5`), reflectance held in 0.02 to 0.8. A stated geometry, not a measurement.
- On lane night: `dusk_compensation` -1.5 stops, called a choice there. The auto key of [10] gives -2.0 stops at 1 cd/m2 and -3.7 at 0.1 against 1,000 (calc); night gives -1.1 and -1.5. `GLOW_KEY` 0.28: a choice.

## A sign error found on the way

`exposure.rs:67`: compensation says "positive = brighter" but multiplies the metered light, so + darkens. Harmless today (always 0). Lanes camera and night both have the one-character fix.

## Not found or not opened tonight

ISO 2720, ISO 12232, CIE 146 and CIE 191 themselves (sold; read through [10, 11, 13, 14]). Leinert 1998 (blocked; used through [6, 9]). Twinkle seen by the naked eye as a measured number. The Cambridge copy of Dravins, Ferwerda 1996 (the file at Cornell holds no text), Kopp and Lean 2011.

## Sources (all opened 2026-12-25)

[1] Osborn et al. 2015, arXiv 1506.06921, eq. 2 and 3.2. [2] Dravins et al. 1997, PASP 109, 173, 5.7. [3] clarkvision.com/reviews/evaluation-canon-7d. [4] clarkvision.com/articles/digital.sensor.performance.summary. [5] Hanel et al. 2018, arXiv 1709.09558, Table 1. [6] Crumey 2014, arXiv 1405.4209, S/P from Leinert's table 13. [7] cam.start.canon, C022 manual, White Balance Settings. [8] onlinemanual.nikonimglib.com/z7_z6, White Balance. [9] Masana et al. 2021, arXiv 2101.01500, Table 4. [10] Krawczyk 2007, thesis, eqs. 4.6, 4.7, 4.11. [11] Gao et al. 2017, Opt. Express 25, 18365, eqs. 1 to 10. [12] Mahroo and Lamb 2004, abstract (ANU repository). [13] Lagarde and de Rousiers 2014, course notes v3.2. [14] Wikipedia, Film speed. [15] luminous-landscape.com/photography-in-space. [16] digitaltrends.com, Pesquet's Nikon D5 frame of a sunset reflection. [17] docs.imatest.com/docs/veilingglare. [18] Koren 2018, EI2018 paper. [19] Erasmus thesis 102424, chapter 2. [20] Patat 2008, arXiv 0801.2270. [21] Lamb and Pugh 2006, IOVS 47, 5138. [22] Jensen et al. 2000, UUCS-00-016. [23] Larson et al. 1997. [24] Wikipedia, Solar constant. [25] w3.org/Graphics/Color/sRGB.html.
