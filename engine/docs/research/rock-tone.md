# What makes a rock face look like rock: tone by scale and dark lines, photo against engine

2026-12-25, scout-rocktone. What the engine should change, in order:
1. **Quiet slabs lack contrast at 1 to 4 m.** On the big Olympus slab at 3 km the photo has 3.4x our contrast at 1 m, 2.1x at 2 m, 1.4x at 4 m. From 8 m up we match. Do not raise 8 to 32 m: elsewhere we are already up to 35 % too strong there.
2. **The quiet slab fades too early.** At one pixel size (1.07 m), 2 m band: photo .15 to .17; our slab drawn close and then averaged .141; drawn at that distance .112. So the 2 to 4 m detail exists close up and is lost by our own fading, while two rougher boxes lose only 2 to 6 %. At 1 m content is missing as well (.089 averaged, photo .14 to .16). Look at `busy` = 0.26 first.
3. **Add short dark marks, above all sideways ones** (ledge shadows, cross joints, shrubs). Pixels at least 40 % darker than both sides: photo 10 %, ours 2 %. The photo's second direction is horizontal; ours is a second steep one.
4. **Near rock (20 m) is about right from 0.1 to 1 m** and weak below 6 cm (.09 against .15 on a 5 m photo wall; other wall, other distance).
5. **Four-block corners do occur in granite:** 23 % of joined corners in the one mapped granite I could read. A rule that forbids them has no support there. For quartzite I found no number.

## Method and limits
- Script: `/home/roman/stw-swarm-scratch/scout-rocktone/measure.py` (146 lines), with `gaps.py`, `fade.py`, `same.py`, `cliffs.py`. Logs: `r5/log.txt`, `r5/faces.jsonl` there, and `out5/` on stw-pod5.
- Luminance is sRGB decoded. It still holds the camera's or our tone curve, so compare ratios by scale, not absolute levels. Plants (greenness > .06) and sky are masked. Dark shrubs pass as rock.
- Contrast by scale: standard deviation of ln luminance in octave bands, named by the width of the feature in metres. Sky noise in the vv014 photo is .014 at 1 m and .009 at 2 m, far below the signal.
- Metres: solved poses cast onto lidar or the 10 m terrain model. Distances across the view; on the slab, down-dip lengths are about 1.8x longer. Hand scales are marked (h).
- Shade: below 0.45 of the median lit luminance.
- Everything in the tables is **measured by me** unless a source is linked. Season is summer or autumn, no snow in any box; dates were not checked.

## Boxes (file, pixels, scale)
| Face | File in /data/stw/refs or swarm | Box | m/px | Range |
|---|---|---|---|---|
| Slab / slab clean / calm | pairs/vv014 photo; current/vv014 | 1290,420,1530,680 / 1330,440,1510,640 / 1345,585,1430,625 | .669 | 3.0 km |
| Left / summit / mid | same | 400,440,560,600 / 700,340,900,460 / 560,440,760,560 | .75 | 3.4 km |
| Olympus wall, slab (h, +-40 %) | olympus/ascent-14, ascent-15 | 985,230,1240,740 / 590,650,900,930 | .004 | near |
| Olympus upper wall (h) | olympus/ascent-15 | 1000,60,1390,330 | .03 | near |
| Red slab (h, +-25 %) | blanche/12 | 620,1050,1000,1200 | .010 | near |
| Cecret headland | alpine ab055 | 1450,760,1900,930 | .05 | 64 to 126 m |
| Cecret lower cliff, upper crag | alpine ab082 | 1300,480,1660,700 / 850,110,1300,230 | .17 / .33 | 318 / 618 m |
| Devils Castle lit / wall | alpine ab043 | 660,230,850,400 / 1000,130,1230,300 | .65 / .56 | 1.0 / 0.9 km |
| Sundial (scale approximate) | blanche/08 | 790,230,920,390 | 1.06 | far |

## Contrast by scale, same place (SD of ln luminance)
"current" = swarm/current. "terrain-b" = its test picture with commit 50eec704, "before" = the older engine picture.
| vv014 box | Picture | 1 m | 2 m | 4 m | 8 m | 16 m | 32 m |
|---|---|---|---|---|---|---|---|
| slab | photo | .252 | .208 | .172 | .141 | .139 | .155 |
| | current | .091 | .115 | .135 | .133 | .138 | .159 |
| slab clean | photo | .239 | .189 | .146 | .107 | .081 | .085 |
| | before | .101 | .122 | .126 | .110 | .103 | .104 |
| | current | .070 | .091 | .106 | .099 | .092 | .093 |
| | terrain-b | .068 | .087 | .098 | .093 | .095 | .095 |
| slab calm | photo | .152 | .114 | .086 | .061 | | |
| | current | .047 | .068 | .077 | .055 | | |
| | terrain-b | .031 | .044 | .053 | .039 | | |
| left | photo / current | | .153 / .121 | .146 / .134 | .119 / .123 | .091 / .101 | .081 / .080 |
| summit | photo / current | | .181 / .167 | .164 / .179 | .143 / .177 | .131 / .175 | |
| mid | photo / current | | .164 / .153 | .169 / .189 | .167 / .193 | .146 / .158 | |

## Contrast by scale, other faces (engine rows are NOT the same face: only a rough guide)
| Range | Face | Bands in metres: value |
|---|---|---|
| near | photo Olympus wall | .031: .152, .062: .161, .125: .165, .25: .163 |
| near | photo Olympus slab / red slab | .031: .097 / .227, .062: .098 / .179, .125: .079 / .140, .25: .079 / .106 |
| near | photo upper wall | .062: .153, .125: .187, .25: .206, .5: .220, 1: .206, 2: .214 |
| near | engine 20 m, terrain-b | .031: .093, .062: .128, .125: .162, .25: .182, .5: .201, 1: .194, 2: .145 |
| mid | photo Cecret headland | .125: .171, .25: .201, .5: .214, 1: .216, 2: .241 |
| mid | photo lower cliff / upper crag | .5: .326 / .393, 1: .284 / .271, 2: .268 / .208, 4: .246 / .171, 8: .231 / .160 |
| mid | engine 200 m, terrain-b-02 | .5: .143, 1: .168, 2: .181, 4: .172, 8: .152, 16: .125 |
| mid | engine olympus-air rib, 690 m (current) | 1: .092, 2: .106, 4: .104, 8: .087, 16: .064 |
| far | photo Devils Castle lit / wall | 1: .181 / .118, 2: .177 / .125, 4: .180 / .139, 8: .175 / .136, 16: .163 / .107 |
| far | photo Sundial | 2: .220, 4: .212, 8: .198, 16: .184, 32: .198 |
| far | engine current/blanche, Twin Peaks | 8: .092, 16: .125, 32: .129, 64: .144 |

The cliffs lane (`cliffs.py`, bands in **pixels** at 2 / 4 / 8 / 16, no solved scale), without and with its wall blocks:
cliffs-01-gully-100m, box 900,220,1260,640: .180 .221 .248 .250 and .200 .245 .283 .272, second line set 60 deg and 0 deg.
cliffs-01-from-500m, box 610,170,1010,640: .176 .207 .214 .195 and .191 .224 .225 .194.
Photos in the same pixel bands: lower cliff .365 .305 .274 .261, headland .163 .192 .213 .215, Devils Castle lit .171 .179 .179 .171.

## Tone (luminance over the median: 5, 25, 50, 75, 95 %)
| Face | All rock | Lit | Shade | Shade share | Colour spread R/G, B/G |
|---|---|---|---|---|---|
| slab clean photo | .15 .67 1 1.28 1.72 | .60 .87 1.09 1.34 1.77 | .04 .14 .25 .37 .47 | 18 % | .050, .046 |
| slab clean current | .37 .79 1 1.21 1.48 | .60 .84 1.03 1.23 1.49 | .07 .18 .29 .38 .45 | 7 % | .044, .056 |
| slab clean terrain-b | .41 .78 1 1.25 1.56 | .59 .82 1.03 1.26 1.57 | .07 .18 .30 .39 .45 | 6 % | .057, .055 |
| summit photo | .23 .49 1 1.59 2.29 | .69 .99 1.39 1.80 2.44 | .15 .28 .38 .49 .59 | 33 % | .100, .067 |
| summit current | .17 .35 1 1.48 1.98 | .71 1.06 1.37 1.67 2.06 | .14 .21 .28 .39 .56 | 37 % | .074, .093 |
| headland photo | .02 .33 1 1.41 1.70 | .67 .99 1.26 1.53 1.73 | .01 .03 .12 .31 .51 | 32 % | .071, .060 |
| near wall photo | .15 .49 1 1.67 2.28 | .73 1.03 1.48 1.88 2.39 | .08 .22 .37 .51 .63 | 35 % | .155, .169 |
| engine 20 m, terrain-b | .03 .70 1 1.22 1.44 | .58 .85 1.06 1.25 1.46 | 0 .01 .14 .37 .46 | 14 % | .080, .066 |

**Critic 1's claim (26 against 39) holds as a ratio.** SD of code values: slab clean 28.9 ours, 46.8 photo (.62); whole slab 41.0 and 55.5 (.74). His ratio is .67. I did not find his box, so 26 and 39 themselves are not confirmed.

## Structure (dark line = at least 18 % darker than both sides, about 11 px long; "deep" = 40 %)
| Face | Dark / deep share | Trace length per m2 | Gap of set 1 / set 2, m | Directions (90 = upright) |
|---|---|---|---|---|
| slab clean photo / current | .350 .102 / .113 .022 | .066 / .033 | 35, 63 / 45, 91 | 90, 0 / 90, 60 |
| left photo / current | .273 .057 / .197 .056 | .062 / .047 | 38, 62 / 31, 84 | 90, 50 / 70, 30 |
| headland photo | .214 .074 | .79 | 1.8, 3.5 | 0, 30 |
| lower cliff photo | .364 .138 | .33 | 8.2, 9.1 | 120, 30 |
| Devils Castle lit photo | .274 .050 | .086 | 26, 42 | 90, 0 |
| near wall photo (h) | .156 .028 | 9.0 | .25, .28 | 0, 30 |
| engine 200 m / 20 m, terrain-b | .191 .064 / .083 .024 | .16 / .99 | 9.5, 12 / 2.0, 4.5 | 90, 60 / 50, 150 |

- Piece length on the slab: median 5.0 m, 90th percentile 8.3 m (current 6.2 and 10.1). The filter needs about 6 px, so shorter ones are missed.
- 27 % of the dark-line pixels on the slab photo are slightly green (19 % of all its rock): some are shrubs, not cracks.
- Plants by terrain slope, vv014 (photo / current): under 35 deg 10 / 3 %, 35 to 45 deg 17 / 5 %, 45 to 55 deg 7 / 1 %, 55 to 65 deg 2 / 0 %. Low for both, dark conifers are missed. Single ledges could not be outlined.

## Spread of joint spacing, and corners where four blocks meet
| Quantity | Value | Method, source |
|---|---|---|
| Gap between dark lines, SD/mean, photo slab clean | .96 +- .08 upright, .78 +- .04 sideways (n 308, 230) | mine, `gaps.py`; streaks and shrubs count too, so **not a joint spacing** |
| Same, Cecret headland / Devils Castle lit / Olympus wall | .97, .79 / .85, .71 / .99, .89 | mine, same limit |
| Same, engine slab clean, current | .67 +- .03, .90 +- .07 (n 126, 35) | mine. All pictures give .5 to 1.15: this test cannot judge the joint pattern |
| Granite spacing | log-normal in shape; no SD/mean given | [Ruf et al. 1998](https://personal.ems.psu.edu/~jte2/references/link120.pdf), p. 248, on Stripa granite |
| Nodes in rapakivi granite, Aland, Finland | X 9,771, Y 32,929, I 48,380: X is **23 % of X+Y**, 10 % of all | [Ovaskainen et al. 2023](https://se.copernicus.org/articles/14/603/2023/se-14-603-2023.pdf), table 3, 1:10 traces, 20,708 m2. They warn that two close Y can be read as one X |
| Siltstone, Pennsylvania (not our rock) | 4 of 218 crossings cut through: 2 % | Ruf et al. 1998, p. 250 |

**Not found:** SD/mean of joint spacing in quartzite or granite; four-block corners in quartzite; block size (our edge-to-edge distance only follows the pixel size). A thesis on the Caples Lake granodiorite may hold spacings; its server refused the download.

## What the engine does now (swarm 1e2b7bcb8, read, not run)
- `layers/geology/shaders/rockface.slang:262`: `busy` = 0.26 on quiet slabs; line 165 scales step, opening, tilt and tone by it. Line 164 lifts it only close up. At 4 m cells (line 270) that leaves a joint .08 m wide in a .67 m pixel, about a tenth darker.
- `layers/materials/shaders/include/quartzite.slang:129`: a cell counts fully above 4 pixels, not at all under 2. The 1 m cells (line 272) are therefore off at vv014. Lines 302 and 312 also flatten varnish and crust with distance.
- Fade test on `live/terrain-b-02-lowsun-fade.jpg`, slab 960,140,1130,330 against the same box 788 px lower, at 1 / 2 / 4 / 8 m: fov 8 .136 .171 .160 .120; averaged 2x2 .089 .141 .144 .111; fov 16 .068 .112 .126 .107. Boxes 700,200,900,400 and 300,250,560,480 lose only 2 to 6 % against the average.
- Photo at the same 1.07 m pixel (`same.py`): slab .155 .172 .162 .139, slab clean .143 .152 .133 .101. Current engine at vv014, same treatment: .065 .102 .130 .131 and .050 .081 .101 .097. The fade picture has a low sun and another crop of the slab, so the split between fading and content is rough.
- That `busy` causes the slab's loss is my reading of the code. Test: set it to 0.6 and measure the slab again.
