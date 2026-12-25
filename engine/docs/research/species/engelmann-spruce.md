# Engelmann spruce (*Picea engelmannii*, PIEN) in the Wasatch

Written 2026-12-24/25 (`sp-engelmann-spruce`). Form: `layers/trees-conifer/src/forms/engelmann_spruce.rs`. "Engine" is swarm/2026-12-25 at 40c8a450f. Marks: **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (judged). [README] means the value was read in this layer's README with its source key, not in the source itself.

## What is wrong today, biggest first

1. **Too short above 2,750 m.** `map.rs` cuts heights to 0.4 between 2,750 and 3,250 m. Port of its rule against the live stems over 1.8 m in FIA (50 / 90%, m; stems per area; band vigour in the port is assumed uniform):

| elevation (m) | spruce, FIA | fir, FIA | engine, both | proposed fir | proposed spruce |
|---|---|---|---|---|---|
| 2,800 to 3,000 | 8.8 / 19.8 | 4.6 / 13.7 | 6.0 / 11.5 | 6.9 / 13.2 | 10.0 / 19.2 |
| 3,000 to 3,200 | 5.8 / 18.0 | 4.0 / 12.5 | 3.6 / 7.0 | 6.0 / 11.6 | 8.8 / 16.8 |
| 3,200 to 3,500 | 6.7 / 14.3 | 4.6 / 7.9 | 2.8 / 5.3 | 4.5 / 8.7 | 6.6 / 12.7 |

   Proposed: factor `1 - 0.35 smoothstep(2900, 3400, z)` for both, spruce 1.45 times the fir. FIA plots lie in forest, so open treeline is shorter than this. conifer-a's run z1 (taller trees everywhere) lost its blind test at vv014; this change is zero below 2,750 m except for the spruce factor.
2. **Spruce does not stand above the fir.** The two share one height rule. In FIA the tall spruces are 1.4 to 1.8 times as high as the tall firs in every belt from 2,600 m up (table above and 23.8 / 17.1 at 2,600 to 2,800 m).
3. **Crown probably too wide.** See "Width": two of three sources put it at 0.70 to 0.85 of the engine's.
4. **Bough angle runs the wrong way through the middle.** `t.powf(0.8)` keeps mid-crown boughs level. In the photographs they rise in the top third and fall below it.
5. **Cones too long and spread too far down**: 50 to 75 mm in the top 28%; measured 25 to 63 mm, photographed in the top 15%.

## Size and place

| quantity | value | mark, source |
|---|---|---|
| height, trees over 12.7 cm DBH, 10 / 50 / 90% | 8.2 / 14.9 / 26.5 m (n 1,793) | M, FIA Utah, twelve Wasatch counties [1] |
| the same at 2,800, 3,000, 3,200 to 3,500 m, 50 / 90% | 15.8 / 26.5, 14.3 / 22.9, 11.6 / 18.3 m | M [1] |
| dominants on good sites | 14 to 40 m, DBH 38 to 76 cm | M [2] |
| elevation in Utah | 2,743 to 3,353 m; to 2,438 m along cold streams; timberline 3,505 m | M [2] |
| elevation of the FIA trees, 5 / 50 / 95% | 2,444 / 3,048 / 3,426 m | M [1]; three of the counties include the Uintas |
| DBH over height, 10 / 50 / 90% | .0131 / .0179 / .0263; dominants .022, open-grown .022 | M [1] |
| live crown over height (uncompacted) | 70 / 90 / 99%; open-grown 96 / 99 / 99; dominants 70 / 85 / 95 | M [1] |
| height growth, mean over life | 0.06 / 0.12 / 0.22 m a year (n 3,975, all Utah) | D: (height - 1.37 m) / age at breast height [1] |

`whorl_m` 0.35 is therefore a visible tier of two to four years, not one year. It was left alone: no count of spruce boughs per metre was found.

## Width

Crown radius (m) of a tree 17.4 m tall with the median DBH of 0.31 m:

| source | radius | what it is |
|---|---|---|
| FVS Utah equation 09305 [3], used now: 0.565 h^0.49 | 2.29 | regression, at Wasatch trees' own sizes |
| Bechtold 2004 [README]: 5.12 + 0.555 DBH (ft, in) | 1.82 | regression on stand-grown trees |
| Brown 1978, table 12 [4]: 0.320 h^0.587 | 1.71 | 23 felled trees, 0.6 to 39 m, northern Rockies, mean of two widths measured on the tree |
| **used here: 0.39 h^0.55** | **1.88** | D, between the last two for tall trees, on Brown's for short ones |

At the sizes of Brown's own trees over 12.7 cm DBH, equation 09305 gives 1.35 times the measured width and Bechtold 0.99 (both computed here). Engine over Brown: 1.32 at 2.5 to 6 m (n 6), 1.18 at 6 to 20 m (n 3), 1.43 above 20 m (n 6), 1.9 below 2.5 m (n 8). The same table's subalpine firs are 1.08 to 1.23 times the engine's fir up to 20 m, so "spruce is 1.6 times as wide as fir" (crown-allometry.md) rests on one equation; Brown's trees say 1.14 at 17 m. Against the change: few trees, from western Montana and northern Idaho, and somewhat slimmer stems than the Wasatch's. It needs a blind look.

## Crown and boughs

| quantity | value | mark, source |
|---|---|---|
| outline z^a (1 - z)^b | a 0.16, b 0.66: .85 / .57 / .32 at half, three quarters, nine tenths (fir .79 / .50 / .26) | D, fit to silhouettes of two photographs [5] [6], rms .056; the first tree's crown length is assumed. The lidar study [7] has no spruce |
| bough chord above horizontal, by share of crown from the base | .95: 38, .83: 17, .75: 13, .66: 5, .55: -30, .45: -26 deg | D, about 20 boughs by eye on [5] [6]; one vigorous tree, one old |
| angle at the stem | -30 + 72 z^1.6 deg | D, fits those chords with 9 deg of sag at the middle: rms 10, engine 15 |
| tip upturn | tips stand 35 to 55 deg up, also on falling boughs: `lift` 1.25 (engine 0.95) | D, same photographs |
| side twigs | hang as curtains, few in the top, nearly all low down: share 0.9 - 0.6 z, mean .60 as now | E, from the photographs |
| sky hidden inside the outline, side view | .58 (vigorous top), .74 (old tree), used .66 | D, pixels on [5] [6] |
| habit in words | "spreading horizontally to somewhat drooping" [README, FNA]; whorls, limbs to near the ground [8]; does not prune itself well, dead lower limbs persist [2] | M |
| boughs per metre, boughs per whorl | not found | engine kept |

## Needles, cones, bark

| quantity | value | mark, source |
|---|---|---|
| needle length | 16 to 30 mm, rarely 35 [9]; "about 1 inch" [8]; used 24 | M / D. The lane brief's 25 to 30 is the upper half of the range |
| needles per metre of sun shoot | 2,160 (engine 2,000) | M [README, San16], saplings at treeline |
| needle width | 1.3 mm | E, engine kept, not found |
| section, set | four-sided, stiff, stomata on all faces, blue-green [9]; crowd the upper side of the twig [10]: `comb` .40 (engine .25) | M; the number is E |
| reflectance | .082 / .104 / .050, one sample; genus .069 / .091 / .036 (n 34) | M, `measured-optics.md`. The engine's .060 / .080 / .037 leaves room for gloss and is kept |
| transmittance | .022 / .031 / .001 (n 34, genus) | M, same. **Engine .007 / .016 / .004: red a third, green half, blue four times** |
| cone length | 25 to 63 mm [2]; 30 to 70, rarely 80 [9]; used 30 to 64, mean 47 | M |
| cone place | hang [8]; upper crown [2]; in [5] rust-brown and crowded in the top 2 to 15% of the height | M; share D |
| cones per tree, share of trees bearing | 60 to 300, one grown tree in three | E, not found |
| cone colour | violet to deep purple in summer, buff-brown ripe (from August) [2] [9] | M in words; numbers are the engine's, E |
| bark | "red to purple-brown; made-up of thin scales" [10]; rarely over 13 mm thick, "not divided into ridges and furrows" [8] | M. Relief 4 mm and all bark colours are E: no spectrum found |

## At treeline

All from Hansen-Bristow and Ives 1985 [11] (Niwot Ridge, Colorado; spruce, fir and limber pine together), **M** unless marked.

| form | what it is |
|---|---|
| flag tree | one upright trunk, boughs on the lee side only above the winter snow; windward boughs low down only. No needles on the lowest 1.0 to 1.5 m (snow mould). Height 3 to 9 m **E** |
| flag mat | mat 1.5 to 2 m high, may exceed 6 m in length, often with an upright leader flagged to the lee. Leader 0.6 to 2 m above the mat **E** |
| mat | usually no higher than 1.5 m, up to 5 m long; seen from the side a triangle, gentle to windward and nearly vertical to lee; windward side brown and broken; widely spaced |
| mat width over length | .45 to .8 **E**, not found |
| belts here | flags from 3,350 m, flag mats from 3,450 m, mats from 3,525 m, 150 m lower on a crest and higher in a hollow **E**, hung on the 3,505 m timberline of [2]. "Mean elevations" of [11] are Colorado's and were not used |

## Telling spruce from subalpine fir

| | spruce | fir | ground |
|---|---|---|---|
| 500 m | stands above the firs, 1.4 to 1.8 times as high; blunter shoulders, a little wider, ragged edge | lower, a thin even spike | heights M [1]; the rest D and E |
| 50 m | boughs sweep down and turn up at the tip, curtains of twigs, sky between tiers; brown cones hang in the top; red-brown scaly stem | short stiff boughs, close and level; dark cones stand up; smooth pale grey stem | words M [2] [8] [10] and [README, FNA]; picture D |

## Wiring (for `col-trees`)

1. `near.rs` `CONIFERS[3]`: `width: (0.39, 0.55), profile: (0.16, 0.66), angle_top: 42.0, angle_base: -30.0`. Leave its `needle_m` at 0.022: there it only sizes the self-shade in `silhouette()`, which is already 0.026 m2 per m of shoot against 0.0097 measured on treeline saplings (0.376 x 12.9 cm2 per 5 cm, [README, San16]; D). The profile and width also sit in `shaders/spires.slang` (twin).
2. `shoots.rs` `grow`: `let ang = if species == 3 { engelmann_spruce::bough_angle_deg(t).to_radians() } else { .. };`
3. `shoots.rs` `habit(3)`: `lift: 1.25`; in `bough` replace `rng.f() < hb.hang` by `rng.f() < hang`, with `hang = hang_share(t)` passed in for spruce.
4. `shoots.rs` `specs()[3]`: trans `[0.022, 0.031, 0.001]`, length `0.024`, per metre `2160.0`, comb `0.40`.
5. `shoots.rs` cones: spruce `p.z > h * 0.82`, length `rng.range(0.030, 0.064)`.
6. `map.rs` line 287: `(1.0 - 0.35 * smoothstep(2_900.0, 3_400.0, ground))`; after the species is known, `height_m * 1.45` for species 3, before the snag's break and the variant. Owner: conifer-a.
7. Treeline forms are not drawn today and the map has no kind left for them: `form`, `tree`, `wind_reach` (multiply a bough's length) and `mat_top` wait for a flag bit on the tree. A flag needs only `wind_reach` in `grow` and a fixed wind azimuth.
8. Far views: `mean_crown_area`, `MEAN_COLOUR`, `SIDE_COVER`.

## Sources

1. FIA DataMart, Utah tree and plot tables (`$STW_DATA/raw/ecology/fia`), computed here with the filters of `layers/trees-conifer/tools/fia_crowns.py`.
2. Alexander and Shepperd, Engelmann spruce, Silvics of North America. https://research.fs.usda.gov/silvics/engelmann-spruce
3. FVS Utah variant overview, table 4.4.1. https://www.fs.usda.gov/fmsc/ftp/fvs/docs/overviews/FVSut_Overview.pdf
4. Brown 1978, Weight and density of crowns of Rocky Mountain conifers, USDA FS INT-197, table 12 (scanned text). https://www.nrfirescience.org/sites/default/files/2023-07/int_rp197.pdf
5. Photograph `Engelmann_spruce_38885382.jpg` in `$STW_DATA/refs/conifer-near` (Wikimedia Commons, see its manifest).
6. Photograph `Engelmann_spruce_119917896.jpg`, same place.
7. Characterizing Crown Biomass and Crown Profiles, Joint Fire Science Program final report (34 spruces felled, mean crown ratio 73%; none scanned). https://www.firescience.gov/ords/prd/jf_jfsp/file/getfile/FINAL_REPORT/527
8. Utah State University, range plants. https://extension.usu.edu/rangeplants/shrubs-and-trees/engelmann-spruce.php
9. Gymnosperm Database. https://www.conifers.org/pi/Picea_engelmannii.php
10. Utah State University, tree browser. https://extension.usu.edu/treebrowser/catalog/spruce-engelmann.php
11. Hansen-Bristow and Ives 1985, Erdkunde 39. https://www.erdkunde.uni-bonn.de/article/download/2081/2070/2084

Tree islands of several stems: `sp-subalpine-fir` has the measured stem counts (`forms/subalpine_fir.rs`, `group`).

Not opened (blocked or missing): FEIS, Flora of North America, Bechtold 2004.
