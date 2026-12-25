# Netleaf hackberry (*Celtis reticulata*, CERE2) and river and black hawthorn (*Crataegus rivularis*, CRRI, and *C. douglasii*, CRDO2)

Numbers for the form in `layers/trees-broadleaf/src/forms/hackberry_hawthorn.rs`. Reflectances are linear Rec.709.
**M** measured or stated by the source, **D** derived here (sum shown), **E** estimate (our judgement).

Both are drawn by `trees-broadleaf` (small trees with single visible leaves). Today the engine draws neither: a search for both names in `trees-broadleaf`, `shrubs` and `ecology` finds nothing. Flora of North America, the USGS vegetation classification and the EcoSIS search could not be read (refused or empty), so no value here rests on them.

## Netleaf hackberry

### Where

| Quantity | Value | | Source |
|---|---|---|---|
| Sites | "dry foothill or valley sites" in much of Utah | M | [USU hackberry] |
| Rock | mean surface rock cover of 241 Idaho stands 39%; 40% of stands have 50% or more, 20% have 75 to 98% | M | [DeBolt] |
| Elevation, 32 Utah specimens north of 40 N (5, 50, 95%) | 1,280 / 1,567 / 1,658 m | M | [GBIF] |
| Elevation, 122 Utah specimens (5, 25, 50, 75, 95%) | 1,150 / 1,295 / 1,422 / 1,567 / 1,742 m | M | [GBIF] |
| Upper limit, Utah | 6,000 ft (1,830 m) | M | [FEIS hackberry] |
| Density or cover per hectare | **not found**; stands run from trees over 10 crowns apart to closed | M | classes in [DeBolt] |

So it belongs to the lowest foothills and canyon mouths (Bonneville benches, quartzite and limestone outcrops), not to the canyon above about 1,800 m.

### Plant

| Quantity | Value | | Source |
|---|---|---|---|
| Height with age | log10 h(m) = 0.428 log10(age) - 0.135; 3.9 m at 50 years (939 trees, R2 0.25) | M | [DeBolt] |
| Trunk with age (diameter at 20 cm) | log10 d(cm) = 0.764 log10(age) - 0.165; 13.6 cm at 50 years (R2 0.53) | M | [DeBolt] |
| Mean dominant tree | 5 m high, 18 cm thick; highest 12 m | M | [DeBolt] |
| Usual height | 7 to 20 ft (2 to 6 m) | M | [FEIS hackberry] |
| Site index (log10 of height at 50 years, sd between stands) | draw 0.74 (0.16), toe slope 0.61 (0.14), rocky draw 0.58 (0.17), lower slope 0.57 (0.19), mid-slope 0.50 (0.18), upper slope 0.48 (0.20), talus 0.47 (0.13) | M | [DeBolt] table 3 |
| Same as heights | 5.5, 4.1, 3.8, 3.7, 3.2, 3.0, 2.95 m | D | 10^index |
| Living stems per plant | mid-slope 2.5, high-water line 1.4 (means); single stem on sheltered sites | M | [DeBolt] |
| Age | to 300 to 400 years | M | [DeBolt] |
| Age mix used | 30 to 120 years, evenly; chosen so that the mean tree is the measured 5 m and 18 cm | E | |
| Crown width over height | 30 / 30 ft = 1.0 | M | [Yavapai] (Arizona) |
| Its spread between plants | 0.8 to 1.25 | E | |
| Form | short trunk, open, widely spreading crown, crooked branches; "spreading, scraggly, often stunted" | M | [Virginia Tech hackberry], search extract of [FEIS hackberry] |
| Twigs | slender, zigzag | M | [Virginia Tech hackberry] |
| Zigzag angle, crown base 0.15 of height, leaf area index 2.5 | **not found** | E | photos |

### Leaves, fruit, bark

| Quantity | Value | | Source |
|---|---|---|---|
| Leaf | 1 to 3 in long, 1 to 2 in wide; 2.5 x 1.5 in; 3 to 8 cm | M | [USU hackberry], [Yavapai], [Oregon State] |
| Length used | 5.5 cm, middle of 3 to 8 cm | D | [Oregon State] |
| Width over length used | 0.65; sources give 1.5/2.5 = 0.60 and 1.5/2 = 0.75 | D | [Yavapai], [USU hackberry] |
| Shape | egg-shaped, widest near the rounded base, smooth edge or a few teeth, rough above, net of raised veins and paler below | M | [USU hackberry], [Virginia Tech hackberry] |
| Widest point | 0.32 of the blade | E | photos |
| Reflectance / transmittance | **no spectrum found**. 0.068, 0.097, 0.044 / 0.059, 0.084, 0.002, the measured white oak leaf (`measured-optics.md`, `leaf_white_oak`), also a thick dull leaf | E | |
| Lower side | 0.125, 0.160, 0.095 | E | |
| Fruit | single round drupe, 1/4 to 3/8 in (6.4 to 9.5 mm), on a stalk of 1/2 to 3/4 in; orange-red to purple, hangs into winter | M | [USU hackberry], [Virginia Tech hackberry]; winter: Utah photos December to March |
| Bark | smooth, grey to red-brown when young with corky warts; old trunks with irregular corky ridges | M | [USU hackberry], [Yavapai], [Virginia Tech hackberry] |
| Bark reflectance | 0.190, 0.160, 0.125, near measured maple bark (0.179, 0.156, 0.111) | E | photos show pale tan-grey |
| Ridge spacing and height | 25 mm, 8 mm | E | 3 photos |

### Seasons

| Quantity | Value | | Source |
|---|---|---|---|
| Leaf-out | first leaves early April to late May | M | [FEIS hackberry] |
| Autumn colour | yellow | M | [Oregon State] |
| Turned leaves in Utah photos (25, 50, 75%) | weeks 42, 44, 46, about day 291, 305, 319 (n 18) | M | [iNaturalist] |
| Same picture up close | green, yellow-green and yellow leaves mixed on one plant; many still green on 2 November; brown leaves hang on in winter | M (seen) | 48 Utah photos |

**It turns about five weeks after the maple and aspen** (day 268.5 in `season.slang`): in a photo of 27 October it is yellow beside a maple already red.

## River and black hawthorn

The two are drawn as one plant: river hawthorn (the usual one in Utah: 167 specimens against 19) with 25% of plants in the wider, toothed leaf of black hawthorn (share: E; Wasatch photo records are 50 to 21, 30%).

### Where

| Quantity | Value | | Source |
|---|---|---|---|
| Sites | stream borders, flood plains, ditches, thickets | M | [Ferns] |
| Elevation, river hawthorn north of 40 N in Utah (n 56; 5, 50, 95%) | 1,388 / 1,700 / 2,213 m | M | [GBIF] |
| All Utah (n 167; 5, 25, 50, 75, 95%) | 1,311 / 1,524 / 1,768 / 2,085 / 2,499 m | M | [GBIF] |
| Forest plots | one Utah plot, 3% cover, at 2,472 m: it is a plant of creeks, which plots miss | M | [FIA] |
| Company | understorey plant, seldom in pure stands; full sun is best | M | [NRCS hawthorn] |
| Photo records between Provo and Ogden canyons | hawthorns 71, water birch 86, alder 44, narrowleaf cottonwood 254 | M | [iNaturalist], counts of people's photos, not of plants |

### Plant

| Quantity | Value | | Source |
|---|---|---|---|
| Height | usually 3 to 5 m, at times 8 (river); 1 to 4 m (black) | M | [Ferns], [FEIS hawthorn] |
| Used | 2 to 5 m, mean 3.5 | D | overlap of both |
| Trunk | up to 6 in at 35 ft: 0.152 / 10.7 = 0.014 of height | D | [Virginia Tech hawthorn] |
| Habit | stems clustered from the base or just above; thicket-forming; shoots from the roots after damage | M | [NRCS hawthorn], [Virginia Tech hawthorn] |
| Stems per plant | 3 to 7 | E | photos |
| Crown width over height | **not found**; 1.1 | E | 4 photos of whole plants, wider than high |
| Dead lower branches | grey, tangled, bare, below a leafy top on old plants | M (seen) | photos 283836571, 283699163 |
| Thorns | straight, strong but few, 0.5 to 1 in (13 to 25 mm) | M | [NRCS hawthorn], [FEIS hawthorn], [USU hawthorn] |
| Thorns per metre of twig | 6 | E | photos |

### Leaves, flowers, fruit, bark

| Quantity | Value | | Source |
|---|---|---|---|
| Leaf length | 1 to 3 in; 3 to 6 cm; 1.5 to 4 in. Used 5.0 cm | M | [USU hawthorn], [FEIS hawthorn], [Virginia Tech hawthorn] |
| Width over length | river 0.50, black 0.68 | E | photos |
| Shape | oval, toothed or shallowly lobed towards the tip, smooth edge below the middle, dark green and shiny | M | [USU hawthorn], [Virginia Tech hawthorn], [NRCS hawthorn] |
| Reflectance / transmittance | **no spectrum found**. 0.066, 0.093, 0.039 / 0.075, 0.106, 0.004: measured cherry leaf (`leaf_chokecherry`), same family | E | |
| Lower side | paler (M, [Virginia Tech hawthorn]); 0.110, 0.145, 0.085 | E | |
| Flowers | white, five petals, 1/2 to 3/4 in or 1/4 to 1/2 in; used 10 to 16 mm | M | [USU hawthorn], [Virginia Tech hawthorn] |
| Flowers per cluster | 8 to 20 | E | 9 photos |
| Clusters per m^2 of crown | 25 | E | photo 115673622 |
| In flower in Utah photos (25, 50, 75%) | river: weeks 18, 21, 22 (n 27); black: the same (n 14); median about day 144 | M | [iNaturalist] |
| Fruit | 1/3 to 1/2 in (8.5 to 12.7 mm), red at first, black when ripe, hangs into winter | M | [USU hawthorn] |
| Colour by date | red in 5 photos of 30 July to 24 August; dark in one of 17 August and in all 9 of 2 to 14 September | M (seen) | Utah photos |
| Bark | smooth and red-brown when young, later dark grey and scaly | M | [Virginia Tech hawthorn], [USU hawthorn] |
| Bark reflectance | young 0.120, 0.075, 0.055; old 0.115, 0.100, 0.082 | E | |

### Autumn

"Good orange-red" ([USU hawthorn], cultivated plants among them). In the photos nine wild plants had turned, 14 September to 29 October, median 18 October (day 291): five yellow, four orange to bronze. Used 55% yellow, 35% orange, 10% red (E).

## Against the engine today

| What a visitor sees | Real | |
|---|---|---|
| Foothill rock without this tree (read from the code, no picture made) | low, wide, crooked grey trees of 3 to 6 m standing in the rock | hackberry missing |
| Broadleaf trees turn around 25 September (day 268.5, clones up to 24 days either side) | hackberry still green in mid October, yellow in early November | five weeks |
| Creeks with birch, box elder, cottonwood, chokecherry only | thorny thickets of 2 to 5 m, white in late May, red then black fruit | hawthorn missing |

## Wiring

1. `lib.rs`: `pub mod forms { pub mod hackberry_hawthorn; }` (merge with other species' lines).
2. `species.rs`: two entries **before** Drummond willow, because `DRUMMOND_WILLOW` is `SPECIES.len() - 1`; array length + 2.
   ```rust
   use crate::forms::hackberry_hawthorn::{hackberry as hb, hawthorn as hw};
   Species {
       name: "netleaf hackberry", symbol: "CERE2",
       height_m: hb::HEIGHT_M, crown_w_over_h: hb::CROWN_W_OVER_H, crown_base: hb::CROWN_BASE, crown_top_exp: 2.6,
       fork: 0.18, stems: hb::STEMS, stem_spread: 0.0, scaffolds: (3, 5), scaffold_deg: 48.0, child_deg: 50.0,
       children: 4, levels: 3, droop: 0.02, dbh_over_h: hb::DBH_OVER_H, crown_lai: hb::CROWN_LAI,
       leaf: LeafShape::Leaflet, leaf_len: 0.13, leaf_refl: hb::LEAF_REFL, leaf_trans: hb::LEAF_T, leaf_under: hb::LEAF_UNDER,
       blade_m: hb::BLADE_M, blade_w: hb::BLADE_W, blade_at: hb::BLADE_AT, bark: hb::BARK, furrow: 0.6,
   },
   Species {
       name: "river hawthorn", symbol: "CRRI",
       height_m: hw::HEIGHT_M, crown_w_over_h: hw::CROWN_W_OVER_H, crown_base: hw::CROWN_BASE, crown_top_exp: 2.4,
       fork: 0.2, stems: hw::STEMS, stem_spread: 0.0, scaffolds: (2, 3), scaffold_deg: 34.0, child_deg: 48.0,
       children: 4, levels: 3, droop: 0.0, dbh_over_h: hw::DBH_OVER_H, crown_lai: hw::CROWN_LAI,
       leaf: LeafShape::Leaflet, leaf_len: 0.13, leaf_refl: hw::LEAF_REFL, leaf_trans: hw::LEAF_T, leaf_under: hw::LEAF_UNDER,
       blade_m: hw::BLADE_M, blade_w: hw::BLADE_W, blade_at: hw::BLADE_AT, bark: hw::BARK_OLD, furrow: 0.3,
   },
   ```
   Branch angles, forks, top exponents, `leaf_len` and `furrow` are estimates and need a look at a picture.
3. Hawthorn, `community_species`, `CANYON`: `(RIVER_HAWTHORN, 50)`, taken from water birch (340 to 320), box elder (130 to 120) and chokecherry (150 to 130). The 5% is an estimate. Creek banks only, times `hw::elevation_weight`.
4. Hackberry: no community of `communities.csv` carries it. It needs a choice by place: rock outcrops, talus and rocky draws, times `hb::elevation_weight(elevation)`. Suggested 3 plants per hectare of such ground (estimate; 0.5% cover at 15.9 m^2 each). `hb::plant(address, seed, site)` gives height and stems; cover to density with `hb::mean_crown_area_m2(site)`.
5. `ecology/shaders/season.slang`: kind 2 (birch and cherry) would turn hackberry at day 268.5. Add a kind with `turn = doy - early * 28.0 - 305.0` and full colour `hb::AUTUMN`. Hawthorn: kind 2 with day 291; 55, 35, 10% of plants yellow, orange, red.
6. Later: `hb::crown_radius` (lopsided crown), `hb::cork_mm` (bark), `hb::twig`; `hw::thorns`, `hw::cluster`, `hw::in_flower`, `hw::fruit_refl` need small geometry in the near pass. `hw::Plant::bare_below_m` is the dead grey skirt.

## The form against the table

Means of 200,000 plants per site: all sites 4.86 m and 18.3 cm (table 5 m and 18 cm). Draw 6.7 m high and 40.9 m^2 of crown, toe slope 5.0 and 23.1, rocky draw 4.8 and 21.9, lower slope 4.7 and 22.2, mid-slope 4.0 and 15.9, upper slope 3.9 and 15.5, talus 3.6 and 11.9. Hawthorn 12.45 m^2. The site weights for the mean over all sites are the stand counts of [DeBolt] table 3; two of the counts are unreadable in the scan and were set by us.

## Tests

Twelve tests in the file, all pass (`rustc --edition 2024 -O --test`, 20,000 addresses for most). Six wrong values were tried and each failed its test: growth intercept, stem shares, turning day, hawthorn stem thickness, one site index, elevation belt. Not run: a crate build, clippy, any render.

## Found on the way

`species.rs` says that `leaf_refl` is the measured value less 0.02 of gloss. Aspen (0.050, 0.074, 0.033) and bigtooth maple (0.068, 0.098, 0.035) hold the measured values without that step (`leaf_aspen`, `leaf_maple`), so with the shader's gloss they come out 0.02 too bright; oak, cottonwoods and the others follow the rule. Read, not rendered.


## Sources

Opened on 2026-12-25.

- [USU hackberry], [USU hackberry catalog], [USU hawthorn]: Utah State University Forestry Extension.
- [DeBolt]: A. M. DeBolt and B. McCune 1995, Ecology of *Celtis reticulata* in Idaho, Great Basin Naturalist 55(3), 237 to 248 (scanned text; digits checked against the equations, unreadable ones left out).
- [FEIS hackberry], [FEIS hawthorn]: USDA Forest Service Fire Effects Information System.
- [Yavapai]: University of Arizona Extension, Yavapai County plants. [Oregon State]: OSU Landscape Plants.
- [Virginia Tech hackberry], [Virginia Tech hawthorn]: dendrology fact sheets.
- [NRCS hawthorn]: USDA NRCS plant guide, *Crataegus douglasii*. [Ferns]: temperate.theferns.info, *Crataegus rivularis*.
- [GBIF]: Utah occurrence records with an elevation of 500 to 4,000 m.
- [FIA]: USDA Forest Service FIA DataMart, Utah, P2VEG_SUBPLOT_SPP and PLOT. No tree records of either genus in Utah's TREE table.
- [iNaturalist]: Utah histograms by phenology annotation (taxa 76203, 161082, 76469; place 52), and 144 thumbnails looked at. No photo is stored in the repository.

[USU hackberry]: https://extension.usu.edu/forestry/tree-identification/other-trees/netleaf-hackberry
[USU hackberry catalog]: https://extension.usu.edu/treebrowser/catalog/hackberry-netleaf
[USU hawthorn]: https://extension.usu.edu/forestry/tree-identification/other-trees/douglas-black-hawthorn.php
[DeBolt]: https://archive.org/download/biostor-239223/biostor-239223_djvu.txt
[FEIS hackberry]: https://research.fs.usda.gov/feis/species-reviews/cellaer
[FEIS hawthorn]: https://research.fs.usda.gov/feis/species-reviews/cradou
[Yavapai]: https://yavapaiplants.extension.arizona.edu/celtis-reticulata
[Oregon State]: https://landscapeplants.oregonstate.edu/plants/celtis-reticulata
[Virginia Tech hackberry]: https://dendro.cnre.vt.edu/dendrology/syllabus/factsheet.cfm?ID=489
[Virginia Tech hawthorn]: https://dendro.cnre.vt.edu/dendrology/syllabus/factsheet.cfm?ID=989
[NRCS hawthorn]: https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_crdo2.pdf
[Ferns]: https://temperate.theferns.info/plant/Crataegus+rivularis
[GBIF]: https://api.gbif.org/v1/occurrence/search?scientificName=Celtis%20reticulata&stateProvince=Utah&country=US&elevation=500,4000&limit=300
[FIA]: https://apps.fs.usda.gov/fia/datamart/
[iNaturalist]: https://api.inaturalist.org/v1/observations/histogram?taxon_id=76203&place_id=52&date_field=observed&interval=week_of_year&term_id=36&term_value_id=39
