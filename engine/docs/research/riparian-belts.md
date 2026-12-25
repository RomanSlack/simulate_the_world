# Vegetation along water: Jordan River, valley creeks, canyon creeks

scout-riparian, 2026-12-25. Scenes and patterns only; species forms are in the species notes of lead 4.

**What the engine should change, strongest first**
1. **Canyon belt is about half as closed as the real one.** Measured on natural creeks at 1,500 to 1,700 m: 0.92 to 0.96 of the first 5 m is under plants over 1 m, 0.79 to 0.90 under trees over 5 m. `streamside.rs` (swarm/canyon) is expected to give 0.5 and 0.2 to 0.36, because the patch factor 1.0 / 0.28 averages 0.46. Divide it by its mean.
2. **Scoured gaps are too long and too many.** Real open stretches of canyon bank are mostly 4 to 8 m long (90th percentile mostly 8 to 19 m; 4 m is the step I can resolve) on 1 to 15% of the bank in most reaches. The engine opens discs of 8 to 19 m on about 19%.
3. **Above about 2,000 m the thicket is Booth and Drummond willow, 2 to 3 m tall, 0.85 closed.** The creek belt has neither, and lets coyote willow climb to 3,000 m (its community is mapped below 1,830 m).
4. **On the Jordan, height above the water decides, not distance.** Below 2 m: 0.3 to 0.7 woody cover. From 2 to 4 m: 0.1 to 0.2 in six of eight reaches. The river has a shrub fringe of 1 to 5 m plants with few trees, not a continuous gallery.
5. **Overhang is a reach, not a share:** crowns cover about 1.8 to 2.7 m of water per bank on wooded canyon creeks and mostly 0.7 to 2 m on the Jordan (share under plants times half the width). A creek under 5 m closes over; the Jordan stays open to the sky.

## How it was measured (M = my own measurement)
USGS point clouds read directly from the public EPT store: `UT_Wasatch_L4_2013` (flown 2013-11-07 to 2014-03-22, **leaves mostly off**) and `NV_USFSR4_2_D23` (2023-08-25 to 28, **leaves on**), [usgs-lidar-public](https://registry.opendata.aws/usgs-lidar/). Reaches about 600 m long on NHD centre lines, a transect every 4 m, 1 m canopy height (highest return above ground, buildings removed where classified). Water edge: where ground first rises 0.3 m above the lowest ground of the transect. Distances run from that edge, both banks pooled. Stations wider than 3 times the median are dropped.
- **Bias, checked on the same Little Cottonwood reach:** 2023 leaf-on cover is higher than 2013 by 0.09, 0.12 and 0.13 in the bands 0 to 2, 2 to 5 and 5 to 10 m (ten years of growth included). So the 2013 rows are low, not high.
- Lidar gives height and cover, not species. "Tree" means over 5 m. Conifers above 2,300 m and lawn trees in the city are counted too.
- Red Butte and City Creek are the best natural references. The Jordan and valley creeks are channelled, cleared and planted: read them as today's state, not as the wild one.
- 2013 heights in the file are ellipsoidal; elevations below have 17 m added.

## Measured profiles (M)
Cover over 1 m / over 5 m by distance from the water. "Open" = share of bank with nothing over 1 m in the first 4 m, then gap length p50/p90. "Hang" = share of the water under plants over 1 m.

| Reach, elevation, flight | Water width (m) | 0-2 m | 2-5 m | 5-10 m | 10-20 m | 20-30 m | Open; gaps (m) | Hang |
|---|---|---|---|---|---|---|---|---|
| Jordan, UTM N 4483 km, 1,329 m, Nov 2013 | 13 | .75/.22 | .74/.24 | .70/.19 | .73/.23 | .72/.28 | .15; 4/24 | .45 |
| Jordan N 4486, 1,321 m, Nov 2013 | 13 | .68/.05 | .72/.08 | .67/.09 | .53/.07 | .47/.08 | .15; 6/16 | .15 |
| Jordan N 4491, 1,312 m, Mar 2014 | 21 | .66/.07 | .47/.06 | .30/.04 | .21/.03 | .24/.04 | .15; 4/10 | .11 |
| Jordan N 4495, 1,306 m | 12 | .47/.17 | .53/.18 | .47/.14 | .14/.03 | .04/.01 | .34; 6/28 | .11 |
| Jordan N 4500 (Murray), 1,298 m | 16 | .45/.14 | .45/.18 | .31/.15 | .25/.14 | .22/.10 | .38; 8/31 | .13 |
| Jordan N 4507, 1,289 m, engineered | 33 | .13/.04 | .12/.04 | .15/.07 | .18/.07 | .14/.06 | .79; 12/84 | .02 |
| Jordan N 4512, 1,286 m | 14 | .60/.43 | .57/.46 | .51/.44 | .41/.33 | .40/.29 | .20; 4/13 | .28 |
| Jordan N 4518, 1,284 m | 16 | .56/.41 | .64/.51 | .49/.41 | .27/.20 | .29/.19 | .25; 4/21 | .23 |
| Little Cottonwood, Wheeler Farm, 1,335 m | 9 | .74/.62 | .83/.72 | .70/.64 | .48/.39 | .44/.35 | .08; 8/26 | .38 |
| Mill Creek, 1,398 m | 4 | .87/.83 | .87/.80 | .79/.72 | .62/.47 | .57/.30 | .05; 4/23 | .50 |
| Big Cottonwood, 1,449 m, **Aug 2023** | 7 | .93/.77 | .89/.71 | .76/.54 | .49/.29 | .44/.25 | .03; 4/8 | .76 |
| Little Cottonwood, 1,550 m, **Aug 2023** | 7 | .89/.63 | .85/.59 | .69/.43 | .62/.33 | .66/.28 | .05; 12/12 | .55 |
| Big Cottonwood, 1,550 m | 7 | .83/.60 | .84/.58 | .70/.47 | .59/.36 | .60/.24 | .06; 4/8 | .56 |
| **Red Butte, 1,545 m** | 4 | .96/.88 | .96/.90 | .95/.90 | .87/.78 | .68/.46 | .01; 4/10 | .96 |
| **Red Butte, 1,701 m** | 6 | .94/.83 | .92/.79 | .88/.76 | .89/.72 | .83/.69 | .03; 4/12 | .91 |
| **City Creek, 1,498 m** | 4 | .94/.82 | .93/.82 | .85/.74 | .82/.70 | .85/.66 | .01; 6/8 | .89 |
| **City Creek, 1,698 m** | 5 | .96/.86 | .95/.84 | .90/.82 | .90/.84 | .93/.84 | .01; 4/4 | .92 |
| Little Cottonwood, 1,780 m, Mar 2014 | 7 | .55/.42 | .62/.48 | .63/.50 | .59/.47 | .53/.41 | .28; 4/79 | .17 |
| Red Butte, 1,950 m | 3 | .86/.59 | .81/.60 | .76/.57 | .85/.67 | .89/.51 | .05; 4/8 | .72 |
| City Creek, 2,000 m | 5 | .57/.33 | .62/.41 | .64/.46 | .71/.51 | .76/.57 | .22; 4/15 | .46 |
| Big Cottonwood, 2,358 m, **Aug 2023** | 5 | .84/.51 | .85/.62 | .82/.66 | .77/.65 | .66/.53 | .06; 4/10 | .75 |
| Little Cottonwood, 2,448 m, **Aug 2023** | 6 | .69/.31 | .65/.36 | .62/.41 | .55/.40 | .42/.25 | .15; 4/18 | .41 |
| Big Cottonwood, 2,500 m, **Aug 2023** | 6 | .79/.42 | .75/.45 | .69/.46 | .65/.43 | .56/.39 | .07; 4/8 | .75 |
| Little Cottonwood, 2,644 m, **Aug 2023** | 5 | .76/.10 | .71/.12 | .58/.15 | .50/.16 | .45/.19 | .13; 4/10 | .73 |
| Big Cottonwood, 2,691 m, **Aug 2023** | 5 | .85/.80 | .79/.76 | .76/.69 | .70/.62 | .71/.62 | .08; 4/8 | .66 |

## Quantities to build from
| Quantity | Value and spread | Where, season | Source |
|---|---|---|---|
| Belt width per bank (first 5 m window with cover over 2 m below 0.3; p25/50/75) | Jordan 0/0/7 to 0/8/19 m (N 4486 to 4500), 0/7/12 (N 4518), 4/30/50 (N 4483); valley creeks 9/14/25 and 12/27/40; canyon mouths 5/9/31 to 9/12/25; upper willow reach 1/5/11 m | rows above | M |
| Same, natural canyon creeks | 23/36/50 m or more: no edge, the belt runs into oak, maple or fir on the slope | Red Butte, City Creek | M |
| Belt width on a 1937 photo, Jordan at Murray | "about a half-mile-wide corridor of wetlands" was lost, both sides together | text, 1937 and 1990 photos | [Jordan River Natural Conservation Corridor Report](https://webarchive.library.unt.edu/eot2008/20080916010847/http:/mitigationcommission.gov/wetlands/pdf/wetlands_jornac.pdf), p. 2-4 |
| Cover over 1 m by height above water, Jordan, first 30 m | under 1 m: .40 to .80; 1 to 2 m: .27 to .70; 2 to 4 m: .16 to .39 (N 4507 excluded: .20, .23, .07) | Nov, Mar | M |
| Bank height 5 to 10 m from the water (median) | Jordan 0.7 to 2.8 m; canyon creeks 1.2 to 4.2 m | | M |
| Shrub share (1 to 5 m plants) in the first 5 m | Jordan N 4483 to 4491 .41 to .64; canyon .05 to .37; Little Cottonwood 2,644 m .60 to .66 | | M |
| Where tree belt gives way to slope scrub | Red Butte 1,545 m: trees .90 at 5 to 10 m, .30 at 30 to 45 m, while 1 to 5 m plants rise from .05 to .33; about 6 to 10 m above the water | Nov | M |
| Canopy height in the first 10 m (median, p90 of cells over 1 m) | Jordan 2.4 to 3.9, 5 to 11 m in the south, 8.6 to 9.3, 13 to 14 m in the north; Wheeler Farm 12, 18; Mill Creek 16, 21; Red Butte 9 to 10, 13 to 14; City Creek 9 to 12, 18; Big Cottonwood 2,691 m 22, 30 (conifers) | | M |
| Crown tops over 5 m within 10 m of the water | natural canyon 87 to 105 per ha, about 9 to 10 m apart inside the canopy; Jordan 13 to 62 per ha. Counts crowns, **not stems**: clumped birch counts once | | M |
| Unbroken run of tree edge (p50/p90) and gap | Jordan N 4512 and 4518: 12 to 16 / 50 to 82 m, gaps 8 to 12 / 27 to 34 m; Wheeler Farm 108/210, gaps 8/8; Red Butte 54 to 348 m, gaps 4 to 8 m | tree over 5 m within 10 m | M |
| Tree canopy, shrub, understorey cover classes | canopy over 75% in 26 of 32 mapped polygons; shrubs 50% or less in 23; understorey 50% or less in 21 | Red Butte, lower canyon and city | [Red Butte Creek Management Plan 2010](https://sevencanyonstrust.org/blog/red-butte-creek-management), table 3.4, p. 3-18 ("all but six" over 75%, 23 and 21 are the plan's counts; 32 rows are my count) |
| Low-flow width there | 4.3 to 10.8 ft (1.3 to 3.3 m) at riffles; bed D50 12 to 75 mm | | same, table 3.1 |
| Bare ground, litter, rock in birch and dogwood stands | bare and litter each slightly over 30% of the surface; rock up to 30% | northern Utah | [Youngblood, Padgett and Winward](https://archive.org/details/CAT31365373), p. 38 |
| Bare share of a meadow creek's water edge | ungrazed 15 years 6.7% (with herbs on bars about 10%), grazed 63 to 66% | Big Creek, Rich County, Utah; no trees | [Platts and Nelson, about 1989](https://www.fs.usda.gov/rm/boise/AWAE/labs/awae_flagstaff/Hot_Topics/ripthreatbib/platts_nelson_charripplantcomm.pdf), table 2 |
| Where cottonwoods establish | bands 0.6 to 1.5 m (coarse bed) or 0.6 to 2.0 m (fine) above late summer level, arcs on point bars | western North America | [Mahoney and Rood 1998](https://www.waterboards.ca.gov/waterrights/water_issues/programs/bay_delta/docs/cmnt091412/sldmwa/mahoney_and_rood_1998.pdf) |

## Order from the water outwards, by elevation
From the community descriptions of Youngblood, Padgett and Winward (189 plots of 50 m2, northern Utah and Idaho), except where marked.

| Elevation | Water's edge | Wet bank | Terrace | Beyond |
|---|---|---|---|---|
| Jordan, under 1,350 m | bar or cut bank, then 1 to 5 m shrubs (M) | shrubs to about 2 m above water (M) | scattered trees in short galleries (M) | dry ground, 0.1 to 0.2 woody (M) |
| 1,450 to 1,830 m | coyote willow to 3 m on scoured bars, "immediately adjacent to flowing water" | water birch over redosier dogwood, overhanging the channel (1,520 to 1,980 m) | box elder band **above** the birch; narrowleaf cottonwood on benches, both generally below 1,830 m | Gambel oak, bigtooth maple, Douglas-fir |
| 1,710 to 2,320 m | thinleaf alder, dense, 3 to 4 m, a narrow stringer right at the water | dogwood (1,740 to 2,180 m) | Booth and Drummond willow where the bottom is wide | fir, sagebrush, oak |
| 1,620 to 2,800 m, mostly over 2,000 m | Booth and Drummond willow, over 2.5 m tall, 85% cover | same, tall forbs under it | sedge or bluegrass meadow | spruce, fir, aspen |

At 2,360 to 2,700 m trees over 15 m, probably mostly conifers, cover .28 to .32 of the first 5 m at 2,358 and 2,500 m (M): conifers stand right at the bank, with the willows in the openings.

## Seen in photos (M, by eye, /data/stw/refs/canyon, boxes x0,y0,x1,y1)
- `c-20795204285` (lower Little Cottonwood, about 8 m wide): willow thicket on both banks, trees behind; left bank a thin strip of bare soil under the leaves (0,380,470,590), right bank hidden by foliage (640,170,1024,680).
- `c-2670138042` (Big Cottonwood): far bank closed foliage down to a dark shaded line at the water (290,60,1024,190).
- `c-2582264195` (Big Cottonwood, high water): one bare scar with exposed roots between closed thickets (376,450,650,590); a single willow stands in the flow (650,440,820,710).
- `c-50364604913` (Little Cottonwood, low water, beside a ruin): cobble bed bare from the water to the shrubs (0,380,330,660). Bare bars are a matter of season: June water hides them.

## Engine today against this
Expected cover of the canyon belt, calculated on the CPU from the niche table and the median bank heights above (random crowns, circle crowns; not a render).

| Distance (m), Red Butte 1,545 m | 1 | 3.5 | 7.5 | 12.5 | 17.5 |
|---|---|---|---|---|---|
| measured over 1 m | .96 | .96 | .95 | .92 | .83 |
| `streamside.rs` now | .51 | .49 | .36 | .29 | .25 |
| with the patch factor divided by its mean | .79 | .77 | .62 | .52 | .46 |

- `streamside.rs:193` (swarm/canyon) patch weight 1.0 / 0.28: patches cover 0.25 of the ground, mean 0.46. `:181` scoured discs 0.42, 4 to 9.5 m. `:57` coyote willow to 3,000 m. No Booth or Drummond willow; `shore.rs` has Drummond for lake shores.
- `place.rs:58-61`: valley groves are discs of 30 to 75 m with 0.62 cover inside and 0.035 outside. Neither depends on distance to water or height above it. The measured pattern is a strip: at N 4518 trees fall from .51 at 2 to 5 m to .20 beyond 10 m.
- `wetland/src/field.rs:41-47`: bars 9 to 37 m wide, bare over the lower 0.3 to 0.8 of that. The README lists the missing willow thickets; the rows N 4483 to 4491 give their cover (.5 to .65) and height (2.5 m).
- `materials/src/lib.rs:312` waters the ground about 230 m either side of the Jordan and `landcover.rs:101` draws up to 0.8 shrub there. Today's river has 0.1 to 0.5 beyond 20 m (N 4483 more). The lost half-mile wet corridor argues for a wide wet zone, but as wet meadow and marsh, so the shrub share is open.

## Not found, not settled
- Padgett, Youngblood and Winward 1989 is not online; I read the same authors' earlier draft for northern Utah. Neither gives belt widths in metres.
- No canyon lidar found between about 1,800 and 2,300 m in Big, Little Cottonwood and Mill Creek; City and Red Butte Creek stand in. Mill Creek canyon has one weak reach (1,551 m, cover .68/.61/.58) and nothing higher.
- Stem spacing and sedge or bare soil under a canopy cannot be read from these clouds. Big Cottonwood 1,709 m was dropped (the water edge failed).
- Grijseels and others 2021 (Ecohydrology, Red Butte Creek lidar) is behind a paywall; only its abstract was seen, so no number from it is used.
