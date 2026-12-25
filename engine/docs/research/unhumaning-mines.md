# Mines, dumps, tailings and gravel pits: where the ground is not natural (rock-tailings, 2026-12-25)

ADR 0004 makes the first world the Natural Present: human landforms are undone. This page says where the mine ground lies, what the engine draws there now, and what was there before. It proposes no look for mine waste. Work list: `tasks/data-pipeline/0016-unhuman-mines.md`.
**M** measured (the source or our own sampling gives it), **D** derived, **E** estimate.

## The short version

1. **The Bingham pit is in the default terrain, and its walls are drawn as rock.** 1,330 ha are 30% bare rock in the rock field, against 1% in the ring around them. That is 401 ha of false cliff.
2. **A detailed map from before the open pit exists**, which research 03 (open question 5) still called unverified: USGS Professional Paper 38, plate 1, surveyed 1899 to 1900, contours every 50 ft (15 m), 1:20,000 class.
3. **The mine very likely makes oak too pale everywhere.** 15% of the Gambel oak cells in the regional field are "barren" in NLCD, at least 58% of those are the pit and the Copperton dumps (D), and `build_albedo.py` counts them as natural ground when it fits the colour of oak.
4. The plant map is already right: Gambel oak on 95% of the pit, greasewood on 87% of the tailings.
5. Two public vector sources give the dumps and ponds. Neither has the outline of the pit itself.

## 1. Where it lies

Command, on a pod, standard library only: `python3 -I pipeline/studies/unhuman/mine_polygons.py OUT.geojsonl`. It writes both sources below.

| place | source and kind | sheet or map | area, ha | |
|---|---|---|---|---|
| Bingham dumps, west part | USMIN mine dump | Bingham Canyon 1969 (1952: 4) | 439 | M |
| Bingham dumps, east part | UGS "Mine Dumps" (Qfm) | Copperton M-219DM | 736 | M |
| the same | USMIN mine dump | Copperton 1999 | 71 | M |
| Copperton tailings | USMIN | Copperton 1999 | 143 | M |
| Lark tailings | USMIN | Lark 1952 | 124 | M |
| Magna tailings pond | USMIN pond | Magna 1952 / 1969 / 1999 | 3,402 / 1,096 / 758 | M |
| the same | UGS "Tailings" | Magna, Baileys Lake, Antelope Island South | 1,122 + 435 + 472 = 2,029 | M, sum D |
| Garfield slag and ponds | USMIN | Farnsworth Peak 1972 | 47 slag, 126 ponds | M |
| Midvale and Murray slag, tailings | USMIN | Midvale 1999, Salt Lake City South 1951 | 45 slag, 90 pond, 16 slag | M |
| Alta, American Fork heads, Big Cottonwood | USMIN | Dromedary Peak 1955 | 1.4 in 13 dumps, 7 of them in or near Alta (40.572 to 40.587 N, 111.639 to 111.636 W) | M |
| Brighton sheet dumps, tailings | USMIN | Brighton 1955 | 0.9 and 5.5 | M |
| Park City dumps, tailings | USMIN | Park City East 1955 | 1.1 in 7 dumps, 94 ponds | M |
| Park City pits, dumps, ponds in one unit | UGS (Qhm) | Park City East, West, Heber City | 142 + 26 + 29 | M |
| disturbed and filled land, gravel pits among it | UGS (Qh, Qfd, Qf) | Sugar House 427, Draper 177, Copperton 899, Magna 825, Fort Douglas 47 | 2,375 | M, sum D |

The sheets show only the larger dumps: many small ones at Alta, Brighton and Park City will be missing (E). Sheet areas of one pond at several dates overlap: use the union, not the sum.

| ground without an open polygon | outline used here | area | |
|---|---|---|---|
| Bingham Canyon pit | OpenStreetMap way 1121082384, 40.501 to 40.553 N, 112.175 to 112.125 W | 1,327 ha (12,516 cells of level 18) | D |
| gravel pits at the Point of the Mountain | OSM ways 1099884077, 1170872719, 1099884079 (40.44 to 40.45 N, 111.91 W) | 309, 226 and 74 ha | D |
| gravel pits west of Jordan Narrows | OSM way 1109089490 (40.460 N, 111.987 W) | 224 ha | D |
| gravel pits at Beck Street | OSM way 33165371 (40.800 N, 111.910 W) | 204 ha | D |
| Harper pit, south of Magna | OSM way 38452506 (40.646 N, 112.060 W) | 147 ha | D |
| pit at the Big Cottonwood mouth | OSM way 806262048 (40.631 N, 111.799 W); see `data-pipeline-0009` | 56 ha (the spike masked 58.8) | D |

OpenStreetMap is ODbL: these outlines are for checking only and must not enter an `open` build (`pipeline/README.md`). The mask needs them drawn again from lidar or public imagery. Areas are cell counts times 0.106 ha, the size of a level 18 cell here.

Size of the pit: 4,570 m wide and about 1,325 m deep [1]; "nearly 4.5 km across and 1,500 m deep" [2]. The waste rock covers over 20 km2, with up to 520 m of height gain, and lay at 37 degrees before regrading [2].

Not found or not reached tonight: the full USGS USMIN set (mrdata.usgs.gov refused the pod), which should also hold the gravel pits; NRCS soil polygons (the service did not answer), although `layers/ecology/data/manifest.json` already counts 31.6 km2 "Pits, mine", 26.3 "Mine wash" and 7.3 "Dumps" in its own SSURGO copy, so the soil map is a third mask source we already hold.

## 2. What the engine draws there now

Sampled on the pod from the default data: terrain `v4` level 19, rock field `v21q` level 18, June albedo `v5-june` level 18. "Ring" is a band from about 160 to 850 m outside. Heights are ellipsoidal.

| place | | height, min to max (median), m | rock share, mean / 90% | rock class | albedo r / g / b |
|---|---|---|---|---|---|
| Bingham pit | in | 1,247 to 2,502 (1,944) | **0.30 / 0.96** | quartzite 72%, granitic 28% | 0.230 / 0.197 / 0.123 |
| | ring | 1,807 to 2,646 (2,205) | 0.01 / 0.02 | quartzite 72%, loose 13%, granitic 10% | 0.193 / 0.170 / 0.103 |
| east dumps (Copperton sheet) | in | 1,657 to 2,249 (1,983) | 0.02 / 0.02 | volcanic 52%, quartzite 40% | 0.242 / 0.203 / 0.129 |
| | ring | 1,614 to 2,312 (1,851) | 0.03 / 0.04 | quartzite 40%, loose 35%, volcanic 18% | 0.186 / 0.158 / 0.098 |
| Magna tailings (Magna sheet) | in | 1,266 to 1,347 (1,331) | 0.00 | loose 100% | 0.188 / 0.158 / 0.109 |
| | ring | 1,267 to 1,400 (1,276) | 0.00 | loose 100% | 0.166 / 0.143 / 0.097 |
| disturbed ground, Copperton sheet | in | 1,426 to 1,950 (1,582) | 0.00 | loose 85%, volcanic 14% | 0.162 / 0.135 / 0.086 |
| Park City East and Heber dumps | in | 1,865 to 2,633 | no rock page | | |

All rows are M. What a visitor sees:
- **Pit: still there**, 1,250 m from rim to floor. Its floor is 560 m lower than the lowest ground of the ring.
- **Its walls are cliffs of natural rock**, 401 ha against 11 ha in the ring. 17% of the pit is steeper than 40 degrees over 33 m (ring 1%). The rock field takes steepness as rock (`layers/geology/tools/build_rock.py`, `Q_CLIFF, Q_RAMP = 47.0, 5.0`) and has no human mask.
- **Dumps: still there**, drawn as natural soil on the old bedrock classes, because the state map is geology under the dump. They are 1.3 times as bright as the ring (D, luminance), so they show as pale aprons.
- **Tailings: still there**, a plateau 55 m above the flat around it (medians, D).
- **Plants are native**: community field `v2` has Gambel oak on 95% of the pit and 96% of the dumps, greasewood flat on 87% of the tailings. So oak grows on pit walls, between the false rock.
- **Colour is the mine's.** `layers/terrain/tools/build_albedo.py:81`, `HUMAN = (21, 22, 23, 24, 81, 82)`, replaces the satellite colour only under those NLCD classes. NLCD 2021 has the pit as 31, barren (95% of cells; dumps 73%; tailings 17% barren and 58% shrub), so it passes as natural.
- **It also leaks out.** The same line lets those cells into the fit of the oak colour (`nat = hok & has & ~human`, line 559). In the finished albedo, oak cells outside `HUMAN` average 0.129 / 0.117 / 0.069; without class 31 they average 0.109 / 0.101 / 0.058 (class 31 alone: 0.240 / 0.205 / 0.127). That is 19% too much red (D). It is measured on the product; the fit was not run again. Class 31 also holds true cliffs, so it cannot simply join `HUMAN`.

Why it is untouched: the only un-humaned terrain is the 2 km disc at the Valley View standpoint (`layers/terrain/README.md`, log of `terrain-0013`; pages `v4n`, chosen by `STW_TERRAIN_PAGES`, `layers/terrain/src/pages.rs`). Here the terrain is Copernicus GLO-30 at level 19 (`layers/terrain/tools/build_pages.py`, `L_GLOBAL, L_COP, L_LIDAR = 11, 19, 23`), not lidar, so the pit is that of the radar years, not today's.

## 3. What was there before

| source | what it gives | |
|---|---|---|
| USGS PP 38 plate 1, "Geologic map of the Bingham mining district" [3] | topography by Peters, Perkins and Ahern, **surveyed 1899 to 1900**, contour interval 50 ft, 2,000 m scale bar, bedrock and stream gravels. We opened it: contours are legible at 300 dpi, with spot heights. It shows Bingham Canyon, Carr Fork, Upper Bingham, Clipper Peak and West Mountain. Whether it reaches past the whole east rim of today's pit is not checked | M |
| its datum | "mean sea level, based upon elevations of Rio Grande Western R.R." The shift to our datum must be fitted on undisturbed ridges | M |
| what it lacks | the east dumps are only partly on it (map edge), and it already has mine workings, trams and small dumps | M |
| USGS 1:24,000 sheets, scans | Garfield 1952, Park City East and West 1955, Fort Douglas 1950, Salt Lake City North 1951; Copperton and Lark have mine polygons dated 1952 and later | M |
| the 1952 sheets for Magna | too late: the ponds are already on them (USMIN sheet date 1952) | M |
| USGS 1:250,000 sheets of 1885 (Salt Lake, Tooele Valley) | before the Magna ponds, but far too coarse for form | M |
| an elevation model from before the mine | none found | |

**Rock before** (plate 1, read by eye): Bingham quartzite over most of the map, with limestone beds up to hundreds of metres long, and a monzonite body at Upper Bingham, where the pit is now. Andesite and terrace gravels lie to the north-east, under today's dumps. The state map in the engine agrees in kind.

**Plants before** [4]: scrub oak and brush "throughout the region", on "a considerable cover of loose material, rock fragments, and soil"; aspen "in the hollows of the higher mountains", most of all on Clipper Peak and West Mountain; sagebrush toward the valley. "An original growth of conifers was cut down for timbering the mines"; "red pine abounded, and single trees often measured 3 feet in diameter". So the natural ground is a brushy, soil-covered hillside with conifers, **not** a rock wall. Red pine is probably Douglas-fir (E).

**Magna before:** the flat lake plain that surrounds the pond, at the ring's 1,276 m (E: nothing opened that shows it).
**Alta and Park City dumps:** each a hectare or less on the sheets. They lie on slopes the size `data-pipeline-0009` can fill from the ring.

## 4. What this suggests

1. Cheapest honest step: mask first. Inside it, no rock from steepness, and albedo from the native community, kept out of the fit. That takes the false cliff's rock and the pale colour away, but the hole stays.
2. Pit and west and south dumps: contours of plate 1 to a surface, fitted on undisturbed ridges.
3. Magna: a plane through the ring, plus the valley-floor roughness of `unhuman_floor.py`.
4. East dumps off the plate: carry the map's gullies downhill with the drainage-aware fill that `data-pipeline-0009` asks for.

## Sources, all opened tonight

[1] Ergun et al. 2023, [ACG, "Leo" failure](https://papers.acg.uwa.edu.au/d/2335_37_Ergun/37_Ergun.pdf).
[2] Nobis and Kenyon 2022, [Mine Closure 2022](https://papers.acg.uwa.edu.au/p/2215_77_Nobis/).
[3] Boutwell, Keith and Emmons 1905, [USGS PP 38, plate 1](https://pubs.usgs.gov/pp/0038/plate-1.pdf).
[4] The same, [report](https://pubs.usgs.gov/pp/0038/report.pdf), pages 27 and 90 of the PDF.
[5] USGS, [Mine waste features](https://services.arcgis.com/v01gqwM5QqNysAAi/ArcGIS/rest/services/Mine_waste_features_polygons/FeatureServer), read through its service.
[6] Utah Geological Survey, [7.5' vector maps](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer), read through its service.
[7] USGS, [The National Map product search](https://tnmaccess.nationalmap.gov/api/v1/products), for the sheet dates.
