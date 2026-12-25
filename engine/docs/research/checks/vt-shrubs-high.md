# Second check: Gambel oak, serviceberry, chokecherry, mahogany, snowberry and ninebark

Agent vt-shrubs-high, 2026-12-25, 00:35 to 00:48. Checked: the tables and form files on `swarm/sp-gambel-oak` (b23f814ff), `sp-serviceberry` (8ee8e7b31), `sp-chokecherry` (59402edc9), `sp-mahogany` (221146754), `sp-snowberry-ninebark` (ea3816288), and how `swarm/col-shrubs` (263693aa3) uses them. Sources were opened again; web pages were read through a tool that quotes them, PDFs as extracted text. Nothing was built as a crate or rendered.

**Result:** no number was typed over wrongly from table to form. One estimated constant is wrong against a Utah record nobody had opened (alderleaf days), one is probably low (Utah serviceberry height), one has the wrong hue but is not drawn (oak autumn). The collector's bloom shift is wrong at height. The tests leave many constants unguarded.

## To change, worst first

| What | Now | Should be | Why |
|---|---|---|---|
| `mix.rs` `accent_on` (col-shrubs) | 1.5 days per 100 m for every accent | 3.8 for spring flowers (first day under 190), 0 for later ones; `RED_ELDERBERRY` accent days then 117 to 158 | Leaves move 3.8 there; serviceberry bloom moves 4.0 and 3.6. At 2,500 m Saskatoon would flower on days 139 to 153, first leaf on 146. Snowberry fruit ripens Aug 20, 17, 21 at 2,333, 2,576, 2,697 m [1] |
| `ALDERLEAF.days` | 110, 140, 270, 295 (estimate) | 97, 128, 268, 286 | Ephraim Canyon, 9 years, 2,280 / 2,405 m: buds burst Apr 30 / May 3, full leaf May 28 / June 5, all leaves down Oct 14 / 19 [2]; taken to 1,700 m with the collector's shifts. 268 stays an estimate |
| `ALDERLEAF.accent_days` | 200 to 265 (estimate) | 200 to 225 | Fruit ripe July 23 / Aug 2, dropped Aug 11 / 3 [2] |
| `UTAH.height_m` | 0.9, 1.7, 2.9 (estimate) | 1.2, 2.4, 3.4 (judgement) | PLANTS: "generally 2 to 4 meters tall" [3]; USU: "average height at maturity is about 15 feet" [4], which the table does not mention. Against it: Montana 1 to 2 m, SW Colorado about 6 ft, six Nevada plants of 1 to 2 m |
| `CHOKECHERRY.accent_share` (col-shrubs) | 0.20 | 0.06 | The table's 30 racemes per m2 x 8.5 x 2.2 cm = 0.056. Both are estimates |
| Oak `stem_r` (col-shrubs, kept on purpose) | 0.0065 | 0.010 to 0.0115 | Half width over height. Chalmers: 4 to 7 cm at a mean height of 1.5 m; eight Utah stands: thickness over height 0.015 to 0.033 [5]; FIA median 0.023 |
| `GAMBEL_OAK.autumn` | 0.120 / 0.116 / 0.040 | about 0.177 / 0.116 / 0.049 (estimate) | A canopy ratio times a green leaf gives olive (G/R 0.97); the same satellite fit has the turned canopy at G/R 0.65. Not drawn: the mix skips oak and maple |

## Value by value

| Subject | Confirmed at the source | Not as the table says, or not in the source |
|---|---|---|
| Oak | Chalmers, tables 1 and 2: diameter 7.2 to 18 (12.6), width 8.5 to 24 (15.9), area 29 to 198 (110), distance 28 to 107 (64), height 1.0 to 2.1 (1.5), stems 4 to 7 cm, 9 of 10 one genet, leaves left on all six dates. USU: 6 to 30 ft, about 5 in, 2.5 to 7 in, 7 to 9 lobes, grey furrowed bark, 4,000 to 8,000 ft. Clary 1986: 5,000 to 34,000 stems per ha, 36 to 117 mm. Clary 1993: 1 m to 23 m, best at 1,700 to 2,300 m, growth ends at 50 and 100 years. NPS days 116 and 143 | Upper leaf side: one USU page says dark green, the other **bright** green. Density curve: its second point assumes the 11.7 cm stand is 5.1 m tall; [5] lists it at 3.5 m. Against the eight stands the curve is 13% low on average and up to 2.1 times off. Leaf-out, "not found for the Wasatch": [5] has buds burst May 23, full leaf June 17 at 2,333 m in Utah, which supports 125 / 150 |
| Serviceberry | FEIS: 1 to 8 m and 1 to 4 m, both Utah elevations, Fish Creek 378/125, 183/140, 162/134, 134/128 cm, bloom about 2 weeks, 78 sprouts, spread to 4.5 m. Montana: leaves 2 to 5 and 1 to 3 cm, petals 8 to 18 and 5 to 10 mm, 5 to 15 and 3 to 6 flowers, fruit 5 to 10 mm. SW Colorado heights and leaves. Leaf days follow from the FEIS calendar | Mean height of Utah serviceberry, above. SW Colorado also gives stems of 1 to 2 in, which fits `stem_r` 0.006. OSU says Saskatoon is usually 6 to 9 m tall (garden source, left out by the table) |
| Chokecherry | NRCS sheet: 12 ft by 13.5 ft, leaf 2 to 4 in by 1 to 2 in. NRCS guide: crown 10 to 20 ft, raceme 3 to 6 in, rhizomes to 35 ft, yellow in autumn. USU: 6 to 25 ft, 4,900 to 10,200 ft, yellow to orange. Illinois: trunk 2 to 6 in at 8 to 25 ft. Minnesota: 20 to 50 flowers, raceme 2 to 4 in. USU forestry: lenticels do not run sideways | USU gives fruit to 1/2 in, not 3/8. No written source has red autumn leaves; 28% red rests on 18 photos |
| Mahogany | USU: 3 to 15 ft, up to 35; leaf 1/2 to 1 in; leaves last two years; tail 2 to 3 in; bark red-brown, furrowed. Virginia Tech: alderleaf leaf 1/2 to 2 in, tail to 3 in, smooth grey-brown bark. Arizona: 10 ft, 4 to 6 ft wide, leaf 1 by 1/2 in | Leaf width of curl-leaf was an estimate (4.5 mm): FEIS has 3 to 10 mm by 10 to 42 mm [6], so it is inside. Alderleaf days and plumes, above |
| Snowberry, ninebark | FEIS: 2 to 4 ft, 1 to 5 ft extremes, all seven Wasatch Plateau dates, the 2,080 m site; ninebark 2 to 7 ft, 2.5 ft by 4.5 ft, 4 sprouts, late July. Burke: leaves 1 to 3.5 by 0.5 to 2.5 cm; 2 to 6 by 2.5 to 6 and 4 to 7 cm. Garden sheet: 4 to 6 ft by 5 ft, "intense red to rose-brown" | The FIA column "Plots" counts **subplots** of 168 m2 (956 under aspen); by plot and stand snowberry is on 73% under aspen, not 57%. The form uses share and cover together, so its mean cover is right |

## Recounted from raw data (pod, `UT_TREE`, `UT_COND`, `UT_PLOT`, `UT_P2VEG_SUBPLOT_SPP`)

- Curl-leaf, seven counties, last visit of each tree: n 491, heights 2.44, 2.74, 3.66, 4.57, 5.18, 6.10, 6.40, mean 4.43 m; trunk 12.4, 20.6, 35.3 cm; stems 38, 21, 14, 9, 18%, mean 2.8; foot 0.10, 0.32, 0.60. **Equal.**
- Snowberry and ninebark in 12 counties: 5,916 subplots on 1,730 plots; share and mean cover under aspen, Douglas-fir and white fir, and snowberry and ninebark under mahogany, **equal**. Ninebark by aspect, per plot: N 32%, NW 19%, NE 11%, 1 to 6% elsewhere, 0 on flat ground: same pattern.
- Chokecherry, all plots: elevation 1,832 / 2,344 / 2,724 m, cover median 10%, mean 15.3% (table, without held-out plots: 1,832 / 2,356 / 2,725, 15.6%).
- Oak stem thickness over height: median 0.0229. **Equal.**
- Alderleaf branch spectra (EcoSIS, CEMO01 and CEMO02) through `spectra_to_rgb.py`: 0.0366 / 0.0391 / 0.0218 and 0.0436 / 0.0461 / 0.0257. **Equal.**

## Colour, cover, season

Leaf colours equal `measured-optics.md` where a spectrum exists (oak, cherry, snowberry upper side). G/R is 1.2 to 1.6 for all leaves but mahogany (1.10 and 1.17), and alderleaf's follows from its spectrum. Curl-leaf at full stand density covers 0.39 of the ground, the plots' median is 0.31 (range 0.11 to 0.64): inside, on the high side. Elevation bands fit 1,300 to 3,000 m.

## Tests

All 44 lane tests pass (rustc on pod 4, wrong values too; one more is a printer and ignored). Do they hold the form to the table? Ten wrong values were put in:

| Wrong value | Caught? |
|---|---|
| serviceberry bloom 23 days late; snowberry twice as tall; curl-leaf 1.2 wide | yes |
| serviceberry leaves 5 times too long; Utah serviceberry 40% taller; snowberry season 30 days late; alderleaf twice as tall; chokecherry leaf doubled; its crown half as wide; 80% of its clones red | **no** |

Heights are mostly compared with the constant itself, not with the table's number. The oak leaf-fall test is tied to Chalmers' table 2, but loosely: 0.48 against 0.57 on day 291.

## Not checked

- The canopy lidar numbers (oak clone shape, rim, tops; crowns on Mount Olympus), the iNaturalist and GBIF fits, the photo counts and the aerial canopy colours: not recounted.
- Could not open: USU "Nurturing Native Plants" (over 10 MB), nwplants.com (expired certificate).
- Not tried: FloraVeg, University of Washington protocol, Mauk and Henderson, Mueggler, Kumar and Rogstad.

## Sources that add something new

1. FEIS, [*Symphoricarpos oreophilus*](https://research.fs.usda.gov/feis/species-reviews/symore)
2. FEIS, [*Cercocarpus montanus*](https://research.fs.usda.gov/feis/species-reviews/cermon), Ephraim Canyon table (first 100,000 characters of the page read)
3. USDA PLANTS, [Utah serviceberry guide](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_amut.pdf)
4. USU, [Range Plants: Utah serviceberry](https://extension.usu.edu/rangeplants/shrubs-and-trees/serviceberry-utah)
5. FEIS, [*Quercus gambelii*](https://research.fs.usda.gov/feis/species-reviews/quegam), stand table and Utah dates (first 100,000 characters read)
6. FEIS, [*Cercocarpus ledifolius*](https://research.fs.usda.gov/feis/species-reviews/cerled) (first 100,000 characters read)
