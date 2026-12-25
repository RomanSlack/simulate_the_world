# The edge between water and land: mountain lakes, creeks, Great Salt Lake

scout-lakeshore, 2026-12-25. Scenes and patterns only. Creek-side plants are in `riparian-belts.md` (scout-riparian).

**What the engine should change, strongest first**
1. **Wet creek stones turn golden brown, not grey.** At the foot of sunlit granite, blue falls 5 to 18 times more than red (3 stones in one graded photo; an algae film is my guess at the cause). `rivers.slang:166` and `blocks.slang` darken all colours alike. Tint the foot, keep the upper edge sharp.
2. **Wet over dry depends on the material.** Soaked quartz sand keeps 0.4 to 0.65 of its reflectance, damp sand about 0.7 ([Nolet 2014](https://doi.org/10.1371/journal.pone.0112151), fig. 9; USGS splib07a). Valley soil keeps only 0.36 / 0.32 / 0.28 (R/G/B) when merely moist (Munsell moist against dry, `measured-optics.md`; no soaked value found). Pale ooid sand keeps 0.9 ([Zhang and Voss 2006](https://web3.physics.miami.edu/~voss/ken/RefPapers/056_ZV_AO_2006.pdf)). One constant (0.58 creeks, 0.48 lakes) is right for soaked sand only.
3. **Tarn level swings 0.6 to 0.7 m and uncovers two kinds of ground:** a pale strip a few metres wide where the bank is stony (by eye), a wide green and brown flat where an inlet comes in (Lake Blanche loses 36 to 45% of its area). The engine has the level swing, not the green flat.
4. **Great Salt Lake at the engine's 1,282.3 m:** marsh touches the water in Farmington Bay (median 60 m), but the south shore keeps 1 to 3 km of bare flat. No white salt rim: that belongs to the north arm behind the 1959 causeway.
5. **Leave alone:** wave height by wind and fetch, bed slope of the Great Salt Lake, willow belt width, dense foam albedo. All four agree with the numbers below.

## How to read the table
M = measured by me tonight. R = read in the full text of the source. Spread is p10 to p90 unless marked. Photo values are linearised sRGB of graded photos: good for hue and sharpness, **not** for absolute reflectance. Boxes are x0,y0,x1,y1 in full-image pixels; files are under `/data/stw/refs/`.

## Wet against dry
| Quantity | Value | Place, season | Method, source |
|---|---|---|---|
| Quartz sand, soaked / dry, blue, green, red, NIR | .56 / .53 / .51 / .49 | Gulf coast beach, one pair | M from field spectra DWO-3-DEL2 ar1, ar2 in [USGS splib07a](https://doi.org/10.3133/ds1035) |
| Same, second pair | .65 / .63 / .62 / .65 | same | M, same source |
| Quartz sand 288 um, mean 400 to 700 nm | dry .33; 10% water by volume .25; 25% .22; over 30% .13 to .14. Ratios .76, .67, .41 | beach sand, laboratory | R, read off Fig. 9, [Nolet 2014](https://doi.org/10.1371/journal.pone.0112151) |
| Ooid sand, dry albedo .6 | wetting takes off about 10% | Bahamas | R, [Zhang and Voss 2006](https://web3.physics.miami.edu/~voss/ken/RefPapers/056_ZV_AO_2006.pdf) |
| Very dark volcanic sand | no significant darkening | Hawaii | R, same |
| Valley soil, moist / dry, R, G, B | .36 / .32 / .28 | Utah valley soils | Munsell pairs, `measured-optics.md` on swarm/optics |
| Creek granite, foot / dry top, R, G, B | .13 / .08 / .01 | Little Cottonwood, sun | M, `canyon/c-7495854890_afd97ee8d.jpg`, (20,372,70,390) over (20,300,70,345); some shade in it |
| Creek granite, golden foot of a second stone | .20 / .08 / .01 | same | M, (190,225,260,265) over (205,150,260,185) |
| Creek granite, damp zone / dry | .44 / .34 / .08 | same | M, (480,75,600,100) over (510,10,590,40) |
| Sharpness of the wet line | luminance .60 to .08 in 15 px on a stone about 50 px wide | same | M, rows 355 to 370 |
| Width of the wet band, tarn rock | no band visible, only a thin dark line at the foot | Lake Blanche, summer | by eye, `blanche/` 12, 14, 17 |

## Waves on small lakes
| Quantity | Value | Place, season | Method, source |
|---|---|---|---|
| Significant height, deep water | .0016 w sqrt(F/g): fetch 200 m gives 3.6 cm at 5 m/s, 7.2 cm at 10 m/s | formula | Shore Protection Manual as printed in [Homorodi](https://pp.bme.hu/ci/article/download/455/212) (R, eq. 5); I computed the examples |
| Check of the formula | height acceptable, somewhat too high; period too long | Lake Neusiedl, 1 m deep, 2005 | R, same |
| Wave amplitude | up to .13 m at 5 m/s (Belle Lake, 900 to 1,000 acres); up to .40 m (Ten Mile Lake, fetch to 7.5 km) | Minnesota | R, [LCCMR report](https://www.lccmr.mn.gov/projects/2017/finals/2017_08e.pdf) |
| Shelter | trees shelter short fetches strongly from the wind (Swan Lake, 350 acres) | Minnesota | R, same |

## Tarns: level, bed, plants
Method for M rows: NAIP 0.6 m air photos and USGS 3DEP lidar 2 m, both through Planetary Computer. Water masks checked by eye. Lakes: Cecret, Catherine, Mary (dammed), Silver Lake Brighton; Blanche has no lidar there and has an old dam wall.

| Quantity | Value | Place, season | Method |
|---|---|---|---|
| Level drop | .6 m (3,024.04 to 3,023.42); about .7 m | Catherine, 1 Jul 2014 to 30 Aug 2024; Cecret, Aug 2011 to Aug 2024 | M, terrain height at the mask edge; different years |
| Retreat of the edge, median | 5.0 m (2 to 16); 1.0 m (p90 2.2); 8.2 m (p90 70) | Catherine; Cecret; Blanche 2011 to 2016 | M |
| Area of Lake Blanche, m2 | 31,660; 31,360; 20,243; 17,362 | 6 Aug 2011; 1 Jul 2014; 8 Aug 2016; 16 Aug 2024 | M |
| Uncovered ring / ground behind it, R, G, B | .70/.69/.62, 45% green; .90/.88/.86; .52/.71/.61, 58% green | Catherine; Cecret; Blanche | M, raw image values. Medians: stony parts are paler than this, inlet flats darker |
| Same at a reservoir | 1.11 / 1.08 / 1.13 (paler) | Lake Mary | M |
| Water edge to nearest shrub | 6.3 m (1 to 33); 3.6 (1 to 15.5); 7.2 (2 to 73); 8.2 (2 to 36) | Cecret; Catherine; Mary; Silver | M, plants .5 to 4 m tall; median height 1.4 to 2.2 m |
| Water edge to nearest tree over 4 m | 22.8 m (6 to 50); 8.0 (1 to 21); 7.1 (1 to 31); 8.5 (1 to 86) | same order | M; tree height in the first 15 m 10.6 to 10.9 m, Silver 17.5 |
| Trees, height above water, p5 / p25 / p50 | 1.1/2.2/2.6 m; .8/2.0/4.6; .2/.8/2.0 | Cecret; Catherine; Silver | M, within 25 m of the edge |
| Shrubs, height above water, p25 / p50 | 1.2/2.1 m; 1.3/1.9; .3/1.6 | same | M |
| Water sedge (Carex aquatilis) | stands in 10 cm of water in autumn, at least 30 cm in spring; also on ground merely saturated | Uinta ponds, one at 3,278 m, others near Mirror Lake | R, [Briggs and MacMahon 1983](https://archive.org/download/biostor-238839/biostor-238839.pdf) |
| Secchi depth | median 2.9 m (quartiles 2.2 to 3.6; 1.4 to 5.1) | 56 Uinta lake stations, 513 readings, June to Sept, reservoirs included | M from [Water Quality Portal](https://www.waterqualitydata.us/) |
| Same | 2.8 m, 16 readings; one Wasatch lake at 2,909 m: 9.1 m | Lake Mary; NLA_UT-10149 | M, same source |
| Bed colour | orange gold at the edge, then green, then blue-green | Lake Blanche | by eye, `blanche/` 08 (0,500,1000,1280), 11 (0,280,700,560) |

## Creeks: foam and wakes
| Quantity | Value | Place, season | Method, source |
|---|---|---|---|
| Foam share of the water in the picture | .28 (.15 to .34); .10 (.04 to .15) between two lips; .34 (.18 to .49) rear riffle | Big Cottonwood, July | M, `canyon/c-2670138042_6064b0e3b.jpg`, (0,240,1024,683), (0,300,1024,480), (300,160,1024,240) |
| Same | .27 (.13 to .35) low flow; .29 (.21 to .34) high flow; .60 (.47 to .66) high flow | Little Cottonwood; Big Cottonwood; Logan River | M, `c-50364604913` (330,390,640,650); `c-2582264195` (330,560,900,768); `c-129256587` (400,620,900,760) |
| How these were counted | grey pixels over .3 of the brightest foam; range = thresholds .5 and .15. Boxes hold some stone and sun glint, and the view is oblique | | |
| Foam against median water, luminance | 4 to 7 times; 2 times in the Logan River | same photos | M |
| Edge of the foam at a lip | 3 px (2 to 11) for 25 to 75% of the rise; the rear stone is 135 px wide. If that stone is 1 m: about 2 cm | Big Cottonwood | M; the stone size is a guess |
| Foam reflectance, visible | dense about .5, average breaking about .4, thin .18; falls 40% at 850 nm, 85% at 1,650 nm | sea water | R, [Dierssen 2019](https://www.frontiersin.org/articles/10.3389/feart.2019.00014) |
| Foam share by slope | see `creek-surface-optics.md` sections 2 and 5 | | already in the repo |
| Wake behind a drowned round stone | 1.08 to 1.31 stone widths, depth 1.5 to 2 radii, Froude .24 to .28 | flume, hemisphere | R, Table 2, [Water 17, 217](https://www.mdpi.com/2073-4441/17/2/217) |

## Great Salt Lake
Landsat Collection 2 surface reflectance, 30 m, 2001 and 2021; levels from USGS gauge 10010000; terrain 3DEP. "Patch" is green over 2 ha, "stand" over 0.5 km2. All distances: median (quartiles). All M unless marked.

| Quantity | Farmington Bay | South shore | Elsewhere |
|---|---|---|---|
| Water to patch, 1,280 m (20 Sep 2001) | 1.4 km (.9 to 2.2) | 1.9 km (1.0 to 3.6) | north arm 7.6, west 14.4 km (Aug 2001) |
| Water to patch, 1,277.2 m (21 Oct 2021) | .4 km (.15 to 1.2) | .6 km (.1 to 1.4) | |
| Water to stand, 1,280 m; 1,277.2 m | 2.0 km (1.3 to 2.8); 2.0 (.85 to 4.0) | 5.2 km (1.9 to 8.2); 6.4 (3.8 to 7.5) | |
| **Water to patch; stand at 1,282.3 m** (terrain contour, plants of 2001) | **60 m (30 to 361); 67 m (30 to 633)** | **1.7 km (.8 to 2.7); 2.6 km (1.3 to 4.0)** | |
| Beach slope near 1,280 m, terrain | .039% (.024 to .076) | .080% (.052 to .148) | from the shoreline shift: north .06%, west .1%, south .2% |
| Ground B/G/R, 30 to 90 m from water, Aug 2001 | .083/.125/.126 | .108/.132/.145 | north arm 90 to 200 m .206/.323/.423 (salt) |
| Ground, 500 to 1,000 m | .150/.191/.209 | .190/.220/.242 | south 1 to 2 km .231/.281/.319 |
| Brine B/G/R | | south arm .036/.038/.016 to .020 (2001); .026/.060/.019 (Aug 2021) | north arm .067/.107 to .116/.127 to .131 (2001) |

- Area (R, [USGS 2023](https://doi.org/10.5066/P9DGG75W)): 2,400 km2 at 1,277.0 m, 3,978 at 1,280.0, 5,523 at 1,282.3.
- Salt crust (R, [UGS RI-276](https://ugspub.nr.utah.gov/publications/reports_of_investigations/ri-276.pdf)): north arm only, 414 square miles in Aug 2014, halite, white to light pink, crystals 1 to 13 mm, about .3 m thick a short way in, up to 2.4 m in the centre; powdery near the water, then grey-brown mudflat.

## What the engine uses now
| Where | Now | Against the numbers |
|---|---|---|
| `water-lakes/shaders/lakes.slang:488-495` (swarm/water-snow) | wet band 2 to 12 cm, keeps .48, neutral | right for soaked sand; too dark for damp sand (Nolet 2014); too pale for moist valley soil (.36/.32/.28, `measured-optics.md`); hue missing |
| `water-rivers/shaders/rivers.slang:165-166` | top .13 m, keeps .58, neutral | value fits; hue missing (change 1) |
| `apps/stw/shaders/blocks.slang:169-171` (swarm/view-lake) | stones keep .48 up to .06 to .20 m, neutral | same |
| `shore/shaders/shore.slang:587` (swarm/water-edge-b2) | keeps .50/.47/.43 R/G/B; brown film only **under** water (line 568) | direction right; let the film climb a few cm above the line on creek stones |
| `lakes.slang:871` | bed tint 1/.80/.48, starts at zero depth | hue agrees with the gold edge |
| `water-lakes/src/bin/water-build.rs:52` | tarn level +.7 m June, +.6 July, +.3 Aug, +.1 Sept, marked UNVERIFIED | size confirmed: .6 to .7 m over a summer; dry and wet years differ as much as months |
| `trees-broadleaf/src/shore.rs:26-30` (swarm/view-lake) | willow belt 14 m, up to 2.2 m above water, 1.1 to 3.0 m tall | agrees |
| `rivers.slang:783` | foam albedo .20 to .43 | agrees with thin .18 to average .4 |
| `water-build.rs:545` | Great Salt Lake bed slope .05% | agrees |
| `water-build.rs:561` | tarn bed slope .15 | Catherine .12 at the edge (.6 m over 5.0 m) agrees; Cecret is steeper, about .7 |

## Not found, not proven
- No measured wet to dry ratio for granite or quartzite; no measured splash or run-up on a small alpine lake.
- **Not measured: stones per metre of shore and how deep they sit.** The photos have no scale I trust. By eye only: at low flow in Little Cottonwood (`canyon/c-50364604913`, left bank, 0,400,400,660) stone touches stone along the whole bank, with no bare soil at the water.
- Wake length in photos, foam against Froude number in Wasatch creeks: not measured.
- Plant cover shares by height at the tarns: my greenness threshold failed on the raw air photos, so I left them out.
- Suspected, not checked: the engine colours the playa from today's satellite image, so the north arm's salt rim may show where its undivided lake should have none.
