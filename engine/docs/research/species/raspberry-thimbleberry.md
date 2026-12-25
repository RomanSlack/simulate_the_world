# Thimbleberry and wild red raspberry

Rubus parviflorus (RUPA) and Rubus idaeus subsp. strigosus (RUID), for the Wasatch Front.
Code: `layers/shrubs/src/forms/raspberry_thimbleberry.rs`.

**Result.** Thimbleberry is a plant of creek banks and of north-facing Douglas fir, **not of aspen**: none of 170 aspen plots of the Wasatch counties has it, 10% of the Douglas fir plots do, and there it covers 0.26% of the ground, in single patches. Raspberry is almost absent from the forest plots (one Wasatch visit). Photos show it rooted between blocks of broken rock, where no plot was laid.

## Native in Salt Lake County?

| Plant | Status |
|---|---|
| Thimbleberry | **Native** (`layers/ecology/data/species.csv`: USDA PLANTS and Kew WCVP, Utah). 429 research-grade [iNaturalist](https://api.inaturalist.org/v1/docs/) records in the county, of 872 in Utah |
| Red raspberry | **Native as the American subspecies, but our species table says "introduced".** `species.csv` line 967 judges the whole species *Rubus idaeus* by Kew's Utah entry, which is for the European garden plant; the same line notes PLANTS "I,N" (both). The wild plant is subsp. *strigosus*, ["native to much of North America"](https://en.wikipedia.org/wiki/Rubus_strigosus). A search summary of Kew's own page for the subspecies lists Utah as native, but the page refused us: **one look by hand is needed**. 31 county records |

The first world has no roads (ADR 0004): the raspberry gets broken rock, not roadsides.

## Cover, from FIA plots (measured)

[USFS FIA DataMart](https://research.fs.usda.gov/products/dataandtools/fia-datamart), Utah tables P2VEG_SUBPLOT_SPP, COND, PLOT; eleven counties from Box Elder to Juab; conditions of 95% or more of a plot; repeat visits count separately. A subplot is a circle of 7.3 m radius (168 m2).

| Forest type, Wasatch | visits | with thimbleberry | its mean cover | all shrubs |
|---|---|---|---|---|
| Douglas fir | 50 | 5 (6 of 200 subplots) | 0.26% | 18.2% |
| subalpine fir | 36 | 1 (2 of 144) | 0.06% | 14.5% |
| aspen | 170 | **0** (all Utah: 3 of 419, 0.007%) | 0 | 17.3% |
| lodgepole; spruce-fir | 64; 71 | 0 | 0 | 12.4%; 13.2% |

Lower bounds: covers under 3% are hardly ever written down. Two Wasatch visits have it where aspen shares the plot with something else: the edge of a grove, not its floor.

| Quantity | Value | Status |
|---|---|---|
| Thimbleberry cover where recorded, Wasatch | mean 7.2, median 5, max 15% (17 records) | measured |
| The six Douglas fir subplots | 9, 8, 15, 5, 5, 10%: mean 8.7% | measured |
| One clone | 14.6 m2 of leaves seen from above | derived: 8.7% of 168 m2, one clone per subplot |
| Elevation, 5 / 50 / 95% | Wasatch 2,134 / 2,313 / 2,597 m (13 visits); Utah to 2,990 m | measured, forest only; it follows creeks lower |
| Facing north (mean cosine of aspect) | 0.40; the other plots 0.12 ([rose-grape](rose-grape.md)) | measured |
| Height layer, Utah | 13 records at 0.6 to 1.8 m, 9 under 0.6 m | measured |
| Raspberry | 21 records, 14 visits in Utah: 2,390 / 2,944 / 3,149 m; cover median 5, max 20%; north 0.50; 8 records at 0.6 to 1.8 m, 13 lower. Wasatch: one visit, lodgepole, 2,944 m, 3% | measured |
| Raspberry on broken rock | rock in the frame in 6 of 12 autumn photos, clearly rooted between blocks in 3 | looked at (iNaturalist, Utah, Colorado, Idaho); its share of a talus edge is **not found** |

## Thimbleberry

| Quantity | Value | Status, source |
|---|---|---|
| Height | 0.9 to 1.8 m (3 to 6 ft); to 2.5 m on the coast | measured: [Colorado](https://coloradowildbuds.com/rubus-parviflorus.html), [Minnesota](https://www.minnesotawildflowers.info/shrub/thimbleberry); [Wikipedia](https://en.wikipedia.org/wiki/Rubus_parviflorus) |
| Height used, 10% / mean / 90% | 0.45 / 0.85 / 1.30 m | estimate: lower than the books, because 9 of 22 Utah plot records stay under 0.6 m |
| Canes | upright, no prickles, at most 15 mm thick, live two years | measured, Wikipedia, Minnesota |
| Cane used | 9 mm at 0.85 m height; first year green, then tan, peeling | thickness estimate; colour words [Virginia Tech](https://dendro.cnre.vt.edu/DENDROLOGY/syllabus/factsheet.cfm?ID=252), Minnesota |
| Canes per m2 | 11 | **estimate**, no count found (lane `canyon` guessed the same) |
| Leaf | one blade, usually 5 lobes, as wide as long: to 15 cm wide (Colorado), 7.5 to 25 cm (Virginia Tech), 10 to 28 cm (Minnesota), to 20 cm (Wikipedia) | measured |
| Leaf used, length x width | **12.5 x 13.5 cm**, single leaves 8 to 19 cm wide | estimate: Colorado is the nearest source |
| Leaf stalk | 6 to 18 cm (2.5 to 7 in) | measured, Minnesota |
| Leaves per cane | 12 (9 to 15), nearly level | **estimate** from photos |
| Leaf area index of a crown | 1.45 | derived: 11 x 12 x 0.0110 m2 (blade fills 65% of its box, estimate) |
| Flower | white, 5 petals, 3.2 to 5.1 cm across (Minnesota), 2.5 to 5.1 (Colorado); 2 to 9 in a cluster | measured |
| Share of a crown that is petal at the peak | 0.01 | derived from estimates: 7.5 open flowers per m2 of 10 cm2 |
| Flowering in Utah, 10 / 50 / 90% | day **151 / 173 / 191** (median 22 June) | measured: 71 iNaturalist records, all heights |
| The same at 1,700 m, as the engine counts | 136 to 176 | estimate: 15 days earlier, if the records stand near 2,100 m (heights not looked up) |
| Ripe or forming fruit | day 185 / 208 / 239; red, 1 to 1.9 cm | measured, 91 records; Wikipedia, Minnesota |
| Coloured leaves | day 228 / 271 / 301 (median 28 September) | measured, 19 records |
| First leaf, full leaf, half turned, half fallen | 110, 140, 275, 290 | estimate; half turned from the row above |
| Autumn colour | clear yellow to ochre, half the blade still green, brown edges; no red | looked at: 6 Utah photos. Reflectance .38 .27 .035 is an estimate between measured aspen yellow-green and yellow |
| Leaf, reflectance / transmittance | .069 .098 .035 / .088 .116 .000 | stand-in: measured sugar maple, [measured-optics.md](../measured-optics.md) |

## Red raspberry

| Quantity | Value | Status, source |
|---|---|---|
| Height | 0.46 to 1.22 m (1.5 to 4 ft); 0.9 to 1.2 m; 0.5 to 2 m | measured: [Colorado](https://coloradowildbuds.com/rubus-idaeus.html), [Minnesota](https://minnesotawildflowers.info/shrub/wild-red-raspberry), [Wikipedia](https://en.wikipedia.org/wiki/Rubus_strigosus) |
| Height used, 10% / mean / 90% | 0.45 / 0.75 / 1.10 m | estimate inside Colorado's range |
| Canes | first year unbranched, bristly, green to reddish; second year side shoots with flowers, then dead | measured (words), Minnesota, Wikipedia; purple-brown in the photos |
| Cane at the ground, canes per m2 | 7 mm, 20 | **estimate**, no count found |
| Leaflets | 5 on first-year canes, 3 on flowering canes | measured, Minnesota |
| Leaflet | 3.8 to 8.9 cm x 2.5 to 5.7 cm (Minnesota); 2.5 to 10 cm long ([Michigan](https://climbers.lsa.umich.edu/rubus-strigosus)) | measured |
| Leaflet used | **6.4 x 4.1 cm** | middle of Minnesota's ranges |
| Whole leaf | 10 x 11 cm | derived: end leaflet 6.4 cm, stalk 1.9 cm, side leaflets 55 degrees out, second pair 1.6 cm lower: 10.6 x 11 cm |
| Leaves per cane | 14 (11 to 17) | **estimate** |
| Leaf area index of a crown | 1.97 | derived: 20 x 14 x 4 leaflets x 0.00176 m2 (blade 67% of its box, estimate) |
| Side shoots of flowering canes | to 20 cm | there are such shoots (Minnesota, Wikipedia); the length is an **estimate** |
| Underside | silvery to white, densely hairy | measured (words), Minnesota, Colorado; .28 .31 .22 is an **estimate** near the measured aspen underside (.230 .260 .149) |
| Flower | white, 0.8 to 1.3 cm: not visible from afar | measured, Minnesota |
| Fruit | red, 0.8 to 1.3 cm, 3 to 8 in a cluster; 0.2% of a crown | size measured, Minnesota; share estimate |
| Flowering | day 162 / 191 / 210 | measured: 56 iNaturalist records, Colorado and Idaho (Utah has one) |
| Fruit | Utah day **210 / 235 / 253** (21 records); Colorado and Idaho 204 / 228 / 251 (453) | measured |
| First leaf, full leaf, half turned, half fallen | 130, 155, 272, 290 | estimate; 6 records of coloured leaves, day 248 to 292 |
| Autumn colour | orange, pink-red and yellow on one plant | looked at: 12 photos; .34 .15 .045 is an estimate |
| Leaf, reflectance / transmittance | .063 .097 .031 / .097 .127 .004 | stand-in: measured Nootka rose (same family), measured-optics.md |

Not found: cane counts, leaf area index, any spectrum of a *Rubus*, talus cover. FEIS, Flora of North America, Jepson, Kew and the paper most likely to have counts (Oleskevich, Shamoun and Punja 1996, Can. J. Plant Sci. 76:187; also Whitney 1982, Can. J. Bot. 60:2697) refused automated reading.

## What the form gives

| Quantity | Thimbleberry | Raspberry |
|---|---|---|
| Mean crown area | 1.29 m2 | 0.73 m2 |
| Ground hidden inside a crown, 1,000 plants from above | 0.614 | 0.514 |
| Cells of 168 m2 with a clone | Douglas fir 3.0% (measured, 6 of 200 subplots), subalpine fir 0.7% (set to give the measured 0.06% cover), aspen 0, creek bank 40% (**estimate**) | talus edge 15%, creek bank 2% (**estimates**), forest 0 |
| Clone radius | 1.8 to 3.6 m (gives 14.6 m2 of cover) | 1.0 to 2.6 m (**estimate**) |

## What the engine draws today

Nothing on the swarm tip. Lane `canyon` has a thimbleberry in its streamside belt (`trees-broadleaf`, 0.5 to 1.2 m, blades of 8 cm that stand for one lobe, 34% of the ground out to 28 m): the form is within this table, the 34% is a guess. Raspberry is drawn nowhere.

## Wiring

For `col-shrubs`, not tonight:
1. `pub mod raspberry_thimbleberry;` in `forms/mod.rs`; in the file replace `#[path = "../kinds.rs"] mod kinds; use kinds::*;` by `use crate::kinds::*;`.
2. Both kinds into the table. Their upland share is under 1 of 64 slots and rounds to zero, as measured. **Do not round it up and do not put thimbleberry under aspen.**
3. Creek banks: if `canyon`'s belt is in, it draws thimbleberry; then set `THIMBLEBERRY.share[4]` to 0, or it is drawn twice.
4. Where they do show: `patch(species, site, cell, seed)` on 13 m cells gives at most one clone (centre, radius); fill it with `crown`, `cane` and `leaf`. Sites: fir (measured), creek bank and talus edge (estimate). Far: `CROWN_COVER` and `mean_reflectance`.
5. Leaf turning uses `turned_q8`; bloom per clone `bloom_day`, at the height of the records.
6. For `ecology`: add a row for the native raspberry (`RUIDS2`, *Rubus idaeus* subsp. *strigosus*) after the check above. Until then rule 6 of that layer keeps raspberry out.
