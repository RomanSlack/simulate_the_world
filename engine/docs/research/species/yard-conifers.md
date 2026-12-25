# Planted conifers of the valley: blue spruce (*Picea pungens*, PIPU) and Austrian pine (*Pinus nigra*, PINI)

Written 2026-12-25 (`sp-yard-conifers`). Form: `layers/trees-conifer/src/forms/yard_conifers.rs`. "Engine" is swarm/2026-12-25 at 521029e00. Marks: **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (judged).

## Decision first: these two trees have no place in the default world

The README and ADR 0004 describe the Earth without settlement: no towns, native plants of about 1800 to 1840. A yard tree is part of the built world.

- **Austrian pine** is from Europe (USU: non-native) [1]. It should never stand in the default world.
- **Blue spruce** is native to Utah, but not to the valley floor: it grows along streams at 1,981 to 2,560 m [2]. The engine does not draw it there. That is the part of this page the default world can use.
- The planted forms are for a "present-day towns" switch, if the owner ever wants one. Until then `town_pick` stays unwired.

**What the engine draws as evergreens in the towns today: nothing below 1,650 m**, by the code of `stand/src/map.rs`: outside conifer communities the stand allows 5% cover times `smoothstep(1650, 1900, elevation)`, as Douglas fir and white fir only. The broadleaf layer places native communities. By its own rules that is right. Compared with a photograph of today's city, the green winter trees are missing. This was read in the code, not rendered.

## Share

| where | value | mark, source |
|---|---|---|
| Salt Lake City, public trees, 2018 (n 86,199): evergreen conifers, all species | 9.1% | M [3] |
| the same, by conifer species | not found: the public PDF is a 5-page summary | |
| South Salt Lake, public trees, 2024 (n 3,264): Austrian pine | 82 trees, 2.5%; 4.3% of the leaf area | M [4] |
| the same: blue spruce | 47 trees, 1.4%; 1.85 of 88.6 acres of leaf, 2.1% | M count and acres, D shares [4] |
| leaf area per tree there | pine 188 m2, spruce 159 m2 | D from [4]: 3.80 and 1.85 acres over the counts; i-Tree model output |
| private yards | not found. Probably more spruce than on public ground | E |
| wild: blue spruce among live stems of the five conifers it grows beside, FIA plots of twelve northern counties | 22 of 10,259, 0.2% | M [5] (subalpine fir 4,129, Douglas fir 2,719, Engelmann spruce 2,051, white fir 1,338). FIA plots seldom hit a stream bank |

## Size

| quantity | blue spruce | Austrian pine |
|---|---|---|
| height, planted, grown | 9 to 20 m (30 to 65 ft) **M** [6]; 9 to 18 m [7] | 12 to 18 m (40 to 60 ft) **M** [8] |
| used, 10 / 50 / 90% | 5 / 11 / 18 m **E** | 5.3 / 12 / 17.6 m: ends are ages 10 and 45 in [9] **M**, middle **E** |
| height by age | wild trees 0.10 / 0.19 / 0.30 m a year, 10 / 50 / 90% (n 188, Utah) **D** [5]: (height - 1.37 m) / age at breast height | Ohio: 5.3 m at 10, 9.6 at 19, 14.5 at 31, 17.6 at 45 **M** [9]; Great Plains about 0.3 m a year for 20 years **M** [9] |
| height, wild, over 12.7 cm DBH, 10 / 50 / 90% | 7.9 / 15.2 / 27.1 m (n 327, Utah) **M** [5] | not wild here |
| crown width | 4.6 to 7.6 m (15 to 25 ft) **M** [6]; 3 to 6 m [7] | 6 to 12 m (20 to 40 ft) **M** [8] |
| crown radius used | planted 0.53 h^0.66 **D**; wild 0.39 h^0.55, the Engelmann line: a wild pair at Bryce Canyon is about 0.19 as wide as tall [12] **E** | 0.29 h **D** |
| stem over height | wild .0149 / .0183 / .0250 **M** [5]; planted .023 **E** | plantation .0137 at age 45, young open plot .031 **D** [9]; used .024 **E** |
| live crown over height | wild 65 / 90 / 99% (uncompacted) **M** [5]; planted "branches extending to the ground" **M** [6] | not found; bole bare to .10 to .30 of the height **E** |

Spruce width: the line goes through (9.1 m, 2.29 m) and (19.8 m, 3.81 m), the paired ends of [6]. Two trees that were not used for the line check it: North Dakota's largest, 25.9 m tall and 9.1 m wide [6] (radius 4.57, line 4.54), and the champion in Wasatch County, Utah, 39.3 m tall and 12.5 m wide [10] (6.25, line 5.98). Pine width: geometric middle of both ranges in [8]; the ends of the ranges give a radius of .25 to .33 of the height.

`near.rs` `crown_dims` cuts every crown at a radius of 4.0 m. That would clip spruces over 21 m and **pines over 14 m**.

## Crown and boughs

| quantity | blue spruce | Austrian pine |
|---|---|---|
| habit | "broad, dense, pyramidal tree with stiff branches horizontal to the ground" **M** [6]; lowest boughs droop with age [7] | broad cone, later a dome that flattens [11]; matures at about 80 years with a flat, round or spreading crown [9]; branches ascending [11] **M** |
| bough angle, top / base | young 50 / 5 deg **D**: chords by eye on [13], 45 at .90 of the crown, 28 at .63, 23 at .40, 8 at .18; old 50 / -15 **E** ("droop with age") | 50 / 5 deg **E** from the words |
| side twigs | stout, **not pendent** **M** [10]: `hang` 0 | stout, needles in tufts: `hang` 0 |
| outline z^a (1 - z)^b | young .40 / .95 **D**, widths by eye on [13], rms .04; old .16 / .55 **E**, looking at [14]; blended by height, 8 to 20 m **E** | young .20 / .75 **E**; old, flat on top, .08 / .22 **D** on [15], rms .165: the tree stands in separate layers that no smooth curve follows; blended from 12 to 24 m **E** |
| tiers | .35 m **E** | one whorl a year, .30 to .39 m a year [9]: .35 **D** |
| sky hidden in the outline, side view | .85 **E** ("dense") | .75 **E** ("very dense", needles kept up to 4 years) |

## Needles, cones, bark

| quantity | blue spruce | Austrian pine |
|---|---|---|
| needle length | 16 to 30 mm [10], 19 to 32 [6], 25 to 32 [2] **M**; used 24 | two together, 80 to 130 mm in subsp. *nigra* [11]; 3 to 6 inches [1] **M**; used 105 |
| needle width | 1.6 mm (1/16 inch) **M** [6] | 1 to 2 mm **M** [11]; used 1.5 |
| section, set | four-sided, stomata on all faces [10], "spread more or less around stems" [7] **M**: `comb` .15 **E** | half-round, all round the shoot |
| needles per metre | not found; 1,900 **E** | not found; 600 (300 pairs) **E** |
| kept for | not found | 3 to 4 years **M** [1] |
| reflectance | **.078 / .103 / .083**, one sample, Colorado **M** (`measured-optics.md`) | genus .082 / .107 / .042 (n 35) **M**; "dark green": its 10th percentile .070 / .092 / .034 is used **D** |
| transmittance | genus .022 / .031 / .001 **M** | genus .032 / .042 / .010 **M** |
| colour from tree to tree | dull green, blue-green to silvery blue **M** [6]. Blend from the genus' green .069 / .091 / .036 (0) to the sample (1): planted .5 to 1.3, wild .1 to .9 **E** | narrow, brightness 10% either way **E** |
| cones | hang, 50 to 120 mm, mostly in the upper crown, pale buff **M** [10]; used 60 to 100 | 50 to 80 mm **M** [9], stand straight out [8], light brown [11] |
| bark | grey-brown [10], scaly, 19 to 38 mm thick [2] **M**; colour numbers **E** | dark grey, thick, deep fissures and plates **M** [11]; colour numbers **E** |

## What a visitor would see wrong

1. A blue spruce drawn with the Engelmann entry is too green: blue over green is .81 in the sample, .46 in the engine's spruce needles.
2. It would hang in curtains (`hang` .60) where a blue spruce holds stiff level tiers.
3. Its crown would be too narrow: at 15 m tall the engine's stand spruce has a radius of 2.13 m, a planted blue spruce 3.17 m. The engine's open-grown variant (times 1.4) comes to 2.98 m, which is close.

## Wiring (for `col-trees`)

Nothing here belongs in tonight's default.

1. Wild blue spruce, worth doing: in `map.rs`, where a conifer is placed, `yard_conifers::wild(addr, seed, elev_dm, stream_dm)` replaces the species near a stream. It needs a stream distance that the map does not have now.
2. Entry: copy `BLUE_SPRUCE` to `CONIFERS`, `habit`, `specs` and `HEIGHTS`, after the existing species, so no index moves. The index of the snag (`CONIFERS.len()`) moves by one: check `shoots.rs` `specs()`, whose last row is the snag.
3. Needle colour per tree: `needle_refl(tree.blue)`.
4. `AUSTRIAN_PINE` and `town_pick` only behind a towns switch that the owner has asked for (ADR 0004 would need a successor).
5. Far views: `mean_crown_area`, `mean_colour`, `SIDE_COVER`.

## Sources

1. Utah State University, tree browser. https://extension.usu.edu/treebrowser/catalog/pine-austrian.php
2. FEIS, *Picea pungens*. https://research.fs.usda.gov/feis/species-reviews/picpun
3. Davey Resource Group 2019, Urban Forest Resource Analysis, Salt Lake City (summary). https://www.slcdocs.com/Planning/Projects/Urban%20Forest%20Action%20Plan/Urban%20Forest%20Resource%20Analysis.pdf
4. South Salt Lake City Council, packet of 11 February 2026, i-Tree report on the 2024 tree inventory, tables 1 and 2. https://www.utah.gov/pmn/files/1388341.pdf
5. FIA DataMart, Utah tree and plot tables, computed here: live trees; sizes over 12.7 cm DBH; all inventory years, so a remeasured tree counts more than once.
6. North Dakota Tree Handbook, III-177. https://www.ag.ndsu.edu/trees/handbook/th-3-177.pdf
7. NC State Extension, *Picea pungens*. https://plants.ces.ncsu.edu/plants/picea-pungens/
8. NC State Extension, *Pinus nigra*. https://plants.ces.ncsu.edu/plants/pinus-nigra/
9. Van Haverbeke, European black pine, Silvics of North America. https://dendro.cnre.vt.edu/dendrology/USDAFSSilvics/106.pdf
10. Gymnosperm Database. https://www.conifers.org/pi/Picea_pungens.php
11. Gymnosperm Database. https://www.conifers.org/pi/Pinus_nigra.php
12. Photograph `Picea pungens Bryce Canyon NP 1.jpg`. https://commons.wikimedia.org/wiki/File:Picea_pungens_Bryce_Canyon_NP_1.jpg
13. Photograph `Picea pungens f.glauca, Miranda de Ebro, Spain.jpg`: one young planted tree, .49 as wide as tall. https://commons.wikimedia.org/wiki/File:Picea_pungens_f.glauca,_Miranda_de_Ebro,_Spain.jpg
14. Photograph `Picea pungens Zeromskiego 1.JPG`: grown park trees, ragged and nearly columnar, one blue-green and one grey-green. https://commons.wikimedia.org/wiki/File:Picea_pungens_Zeromskiego_1.JPG
15. Photograph `Black pine - Pinus nigra 01.jpg`: one old open-grown pine, .85 as wide as tall. https://commons.wikimedia.org/wiki/File:Black_pine_-_Pinus_nigra_01.jpg

Not opened (blocked): the Urban Tree Database (McPherson and others 2016), which should hold measured city crowns of both species and is the first thing to try next; the Salt Lake City TreeKeeper inventory; the FVS crown equations.

## Tests

`rustc --edition 2024 -O --test yard_conifers.rs`: 10 pass over 8,000 trees of each kind. With five wrong values put in (spruce width, both town shares, the planted mean colour, one height) the matching tests fail. The bound on the old pine's outline was set after its fit was seen (.165, bound .17). Reference trees are one per outline.
