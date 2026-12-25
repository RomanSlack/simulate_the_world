# Western chokecherry (*Prunus virginiana*, PRVI)

Numbers for the form in `layers/trees-broadleaf/src/forms/chokecherry.rs`. Reflectances are linear Rec.709.
**M** measured or stated by the source, **D** derived here (sum shown), **E** estimate (our judgement).

FEIS, Flora of North America and eFloras were not readable tonight (blocked or bot check), so nothing here cites them. The comment "FEIS, Johnson 2000" in `species.rs` was not checked.

## Where and how much

| Quantity | Value | | Source |
|---|---|---|---|
| Elevation, Utah | 4,900 to 10,200 ft (1,490 to 3,110 m) | M | [USU range plants] |
| Elevation of 300 Utah specimens (5%, median, 95%) | 1,486 / 2,012 / 2,682 m; 92% lie in 1,400 to 2,700 m | M | [GBIF] |
| Elevation of 376 Utah forest plots with it (5%, median, 95%) | 1,832 / 2,356 / 2,725 m | M | [FIA] |
| Forest types of those plots, most common | deciduous oak 110, aspen 107, Intermountain maple 47, Douglas-fir 29, white fir 25, mountain mahogany brush 21 | M | [FIA], names from the [FIA guide] |
| Cover on a subplot where recorded (3% and up) | median 10%, mean 15.6%, 95% at 45%, highest 85% (688 records) | M | [FIA] |
| Sites | moist foothill and canyon soils, stream banks; with willow, aspen, alder | M | [USU range plants] |

## Plant

| Quantity | Value | | Source |
|---|---|---|---|
| Height, open sites | 6 to 25 ft (1.8 to 7.6 m), rarely over 30 ft | M | [USU range plants], [NRCS guide] |
| Mean height and width of plants | 12 ft (3.66 m) high, 13.5 ft (4.1 m) wide | M | [NRCS black chokecherry] |
| Width over height | 13.5 / 12 = 1.125 | D | same |
| Width of a mature crown | 10 to 20 ft (3.0 to 6.1 m) | M | [NRCS guide] |
| Height in forest understorey, share of its cover by layer | 0 to 2 ft 3.2%, 2.1 to 6 ft 63.5%, 6.1 to 16 ft 33.0%, over 16 ft 0.3% | M | [FIA], layers from the [FIA guide] |
| Upper ends used inside those layers | 4.0 m and 6.0 m | E | |
| Trunk thickness | 2 to 6 in at 8 to 25 ft | M | [Illinois wildflowers] |
| Height over trunk diameter | 96/2 = 48, 300/6 = 50 | D | same |
| Same for crowded sprouts | 62 to 110 | E | |
| Rhizome reach | up to 35 ft (10.7 m) from the base | M | [NRCS guide] |
| Habit | dense thickets from rhizomes and basal sprouts; stems slender, erect to slightly spreading, often leaning and crooked | M | [USU range plants], [Minnesota seasons] |
| Stems per m^2, stem spacing, clone size | **not found**. Used: 2.5 per m^2, 0.56 m lattice, mean clone 22.8 m^2 | E | |
| Leaf area index | **not found**. 3.0 kept | E | |

## Leaves

| Quantity | Value | | Source |
|---|---|---|---|
| Length | 2 to 4 in (5.1 to 10.2 cm), middle 7.6 cm; USU: 1 to 3.5 in | M | [NRCS black chokecherry], [USU range plants] |
| Width over length | 0.50, 0.55, 0.58, 0.51, 0.67 in five sources, mean 0.56 | D | range middles: [NRCS black chokecherry], [NRCS guide], [Minnesota seasons], [Minnesota wildflowers], [University of Utah] |
| Shape | elliptic to egg-shaped with the wide end out, fine sharp teeth, short tip | M | [Minnesota seasons] |
| Reflectance / transmittance | 0.0658, 0.0929, 0.0388 / 0.0748, 0.1064, 0.0043 | M | `measured-optics.md`, `leaf_chokecherry` (black and pin cherry, 24 leaves; not PRVI itself) |
| Lower side | paler (M, [USU range plants]); 0.115, 0.150, 0.090 | E | no spectrum found |

## Flowers and fruit

| Quantity | Value | | Source |
|---|---|---|---|
| Raceme length | 2 to 4 in; 3 to 6 in; 1.5 to 4 in. Used 5 to 12 cm | M | [Minnesota wildflowers], [NRCS guide], [Colorado wildbuds] |
| Raceme width | 0.75 to 1 in (1.9 to 2.5 cm) | M | [Minnesota seasons], [University of Utah] |
| Flowers per raceme | 20 to 50 | M | [Minnesota wildflowers] |
| Flower diameter | 1/4 to 1/2 in (6.4 to 12.7 mm) | M | [NRCS guide], [Minnesota seasons] |
| Position | end of this year's leafy shoots | M | [NRCS guide] |
| Attitude | spreading to hanging, 70 to 160 degrees from up | E | 24 Utah photos |
| Racemes per m^2 of crown | 30 | E | same photos |
| Flowering in Utah photos (10, 25, 50, 75, 90%) | day 116, 116, 130, 151, 158 (n 167; the week 17 peak is one naturalist event) | M | [iNaturalist] |
| Delay with elevation | 2.44 days per 100 m, sd 20 days (248 specimens, April to July, date against elevation) | D | [GBIF] |
| Full flower | day 130 at 1,500 m (elevation of the photos: E), day 154 at 2,500 m | D | |
| Fruit in Utah photos from July (10, 50, 90%) | day 200, 228, 263 | M | [iNaturalist] |
| Fruit | dark red to black, 1/4 to 3/8 in (6.4 to 9.5 mm) | M | [NRCS guide], [USU range plants] |
| Fruits per raceme | 4 to 25 | E | 24 Utah photos |
| Petal and fruit colours | in the code | E | |

## Autumn

The written sources do not say red: "bright yellow to orange" ([USU range plants]), "yellow" ([NRCS guide], [Minnesota seasons]). Utah photographs show all three. Among the 48 autumn and fruit records we viewed, 18 were wild plants with turned leaves: 7 yellow, 6 orange, 5 red to purple-pink (by eye; people photograph bright plants, so red is probably over-counted). Used: 39 / 33 / 28% of clones. Orange and red reflectances are estimates; yellow is the aspen gold of `season.slang`. Purple summer leaves are garden cultivars ('Schubert'): never draw them wild.

Coloured leaves in Utah photos, weeks 36 to 45 (25, 50, 75%): day 263, 277, 291 (n 39, mostly low sites).

## Bark

Twigs red-brown to orange-brown; bark grey to black with reddish-white corky lenticels; "trunk is dark red" ([USU range plants]). Young stems smooth red-brown, old ones grey-black and fairly smooth ([USU forestry]). **Lenticels are dots, not bands**: they "do not extend horizontally like many other Prunus species" ([USU forestry]); the NRCS guide sees them in horizontal rows. So the "pale lines" of the brief should be rows of short dots. No bark spectrum found: red-brown 0.110, 0.068, 0.052 is an estimate; old wood 0.100, 0.086, 0.070 takes the level of `bark_oak` and `bark_pine`.

## Against the engine today (`CHOKECHERRY`, species 9)

| Field | Engine | Table | |
|---|---|---|---|
| `height_m` under aspen (`ASPEN_UNDER`) | 1.2 to 3.2 m | 67% of cover is under 1.83 m | too tall |
| `crown_w_over_h` | 0.75 | 1.125 | a third too narrow |
| stems | 3 to 7 from one collar | thicket, stems apart | wrong habit |
| `leaf_trans` red / green | 0.056 / 0.092 | 0.075 / 0.106 | 25% and 13% too dark against the light |
| `leaf_refl` blue | 0.030 | 0.019 (0.0388 less 0.02 gloss) | 1.6 times too blue; red and green are right |
| `bark` | 0.12, 0.10, 0.085 (grey) | red-brown stems | hue wrong |
| autumn (`season.slang`, kind 3) | gold; the reddest 20% of clones go up to 40% toward maple red | about a quarter red | too yellow |
| flowers, fruit | none | white for two weeks, then dark fruit | missing |
| blade | 7.5 cm, 0.50 wide | 7.6 cm, 0.56 | length right |

## Which layer draws it

`trees-broadleaf`, wherever single plants show: it has the leaf geometry, the season, the canyon belt (`streamside.rs`) and the aspen understorey. The near pass of `shrubs` knows one broad lobed oak leaf and cannot show an oval one. `shrubs` keeps the far canopy of oak thickets and should not add chokecherry plants of its own, or both layers fill the same ground.

## Wiring

1. `lib.rs`: `pub mod forms { pub mod chokecherry; }` (merge with other species' lines).
2. `species.rs`, entry 9, `use crate::forms::chokecherry as cc;`, change only:
   ```rust
   height_m: cc::HEIGHT_M, crown_w_over_h: cc::CROWN_W_OVER_H,
   stems: cc::STEMS, stem_spread: cc::STEM_SPREAD, dbh_over_h: cc::DBH_OVER_H,
   leaf_refl: cc::LEAF_REFL, leaf_trans: cc::LEAF_T, leaf_under: cc::LEAF_UNDER,
   blade_m: cc::BLADE_M, blade_w: cc::BLADE_W, blade_at: cc::BLADE_AT,
   bark: cc::BARK_YOUNG,
   ```
   Colour lines are safe alone. The form lines need a look: `stem_spread > 0` takes another path in `crown.rs` (no scaffold limbs), so far only with `shell: false`; try `shell: false` in `habit` for "PRVI" too.
3. `place.rs`, `ASPEN_UNDER`: chokecherry height `(0.6, 2.2)` instead of `(1.2, 3.2)`. Uniform heights weighted by crown area then put (1.83^3 - 0.6^3) / (2.2^3 - 0.6^3) = 57% of cover under 1.83 m (table 67%, today 14%). Better: `cc::height_mm(address, seed, Site::Understorey)`.
4. `season.slang`, kind 3 (autumn lane's file): `red = smoothstep(0.15, 1.16, hue)` for cherry puts 39% of clones under 0.15 (yellow), 33% at 0.15 to 0.6 (orange) and 28% above (red).
5. Thickets in draws: `cc::stems` gives feet, heights and leans; `cc::MEAN_CROWN_AREA_M2` turns a cover into clones per m^2 (`density = -ln(1 - cover) / area`). `cc::raceme`, `cc::in_flower`, `cc::fruit_refl` need a small leaf-card kind in `leaves.slang`; until then `mean_leaf_refl` is the far colour of leaves only.

## Tests

Ten tests in the file (4,000 addresses each for heights, outlines, racemes and autumn; 1,200 clones for stems). Three wrong values were tried and each failed its test: FIA class shares, leaf green over red, raceme length.

## Sources

All opened on 2026-12-24.

- [USU range plants]: Utah State University Extension, Range Plants of Utah, chokecherry.
- [USU forestry]: Utah State University Forestry Extension, common chokecherry.
- [University of Utah]: campus tree tour, chokecherry.
- [NRCS guide]: USDA NRCS plant guide and fact sheet, *Prunus virginiana*.
- [NRCS black chokecherry]: USDA NRCS plant fact sheet, var. *melanocarpa*, Upper Colorado Environmental Plant Center.
- [FIA]: USDA Forest Service FIA DataMart, Utah tables P2VEG_SUBPLOT_SPP, PLOT and COND (local copy in `$STW_DATA/raw/ecology/fia`), without the 279 held-out plots. There are no PRVI rows in the TREE or SEEDLING tables, so FIA has no stem sizes for it.
- [FIA guide]: FIA Database Description and User Guide for Phase 2, version 6.0 (2014), P2 vegetation tables, LAYER.
- [GBIF]: 300 of 426 Utah occurrence records with an elevation.
- [iNaturalist]: Utah observation histograms by phenology annotation (taxon 54835, place 52), and the 24 best voted records each for flowers, fruit and coloured leaves. The photos were only looked at; none is stored.

[USU range plants]: https://extension.usu.edu/rangeplants/shrubs-and-trees/chokecherry
[USU forestry]: https://extension.usu.edu/forestry/tree-identification/other-trees/common-chokecherry
[University of Utah]: https://facilities.utah.edu/tree-tour/chokecherry/
[NRCS guide]: https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/cs_prvi.pdf
[NRCS black chokecherry]: https://plants.usda.gov/DocumentLibrary/factsheet/pdf/fs_prvim.pdf
[Minnesota seasons]: https://minnesotaseasons.com/Plants/chokecherry.html
[Minnesota wildflowers]: https://www.minnesotawildflowers.info/tree/chokecherry
[Illinois wildflowers]: https://www.illinoiswildflowers.info/trees/plants/chokecherry.html
[Colorado wildbuds]: https://coloradowildbuds.com/prunus-virginiana.html
[FIA]: https://apps.fs.usda.gov/fia/datamart/
[FIA guide]: https://arb.ca.gov/regact/2014/capandtradeprf14/4_FIADB_user%20guide_6-0p2_5-6-2014.pdf
[GBIF]: https://api.gbif.org/v1/occurrence/search?scientificName=Prunus%20virginiana&stateProvince=Utah&country=US&elevation=500,4000&limit=300
[iNaturalist]: https://api.inaturalist.org/v1/observations/histogram?taxon_id=54835&place_id=52&date_field=observed&interval=week_of_year&term_id=12&term_value_id=13
