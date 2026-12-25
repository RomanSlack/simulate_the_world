# Woods' rose and creeping Oregon grape

Rosa woodsii (ROWO) and Mahonia repens (= Berberis repens, MARE11), for the Wasatch Front.
Code: `layers/shrubs/src/forms/rose_grape.rs` (rose), `layers/flowers/src/forms/oregon_grape.rs` (grape).

**Result.** Oregon grape is **not a carpet** here. Forest inventory plots of the Wasatch counties give it 1.1% of the ground under Douglas fir and white fir, 0.5% under bigtooth maple and 0.1% under aspen and under Gambel oak. It grows in patches: where a 7.3 m circle has it at all, the median is 5% cover and the most 35%. Rose is rarer still on the slopes (0.3% at most); its thickets belong to the creek banks, where we have no plot data.

## Which layer draws it

| Plant | Layer | Why |
|---|---|---|
| Woods' rose | `shrubs` (crown kind), and the streamside belt of lane `canyon` | 0.5 to 2 m, woody, clonal: a crown of the lidar class 0.5 to 2 m |
| Oregon grape | `flowers` (instanced mesh in drifts) | 10 to 25 cm: under the lidar's 0.5 m floor and the 2 m crown lattice of `shrubs`. `flowers` already has meshes, drifts, habitats under trees and bloom. `micro-plant` is a zoom into one blade, not a field of plants |

`flowers` draws a plant only while it blooms. An evergreen needs a presence that does not follow the bloom, or the grape is gone from June to March.

## Cover, from FIA plots (measured)

Source: [USFS FIA DataMart](https://research.fs.usda.gov/products/dataandtools/fia-datamart), Utah tables P2VEG_SUBPLOT_SPP, COND and PLOT, inventory years 2000 to 2022, read from `$STW_DATA/raw/ecology/fia`. Conditions covering 95% or more of a plot, eleven counties from Box Elder to Juab as in `ground-litter/tools/fia_loads.py`. A subplot is a circle of 7.3 m radius (168 m2). Repeat visits count as separate plots.

| Forest type | plots | grape: plots with it | mean cover | share of shrub cover under 0.6 m | rose: plots with it | mean cover | share of all shrub cover |
|---|---|---|---|---|---|---|---|
| Douglas fir | 37 | 38% | 1.06% | 24% | 11% | 0.26% | 1.6% |
| white fir | 19 | 32% | 1.08% | 23% | 5% | 0.20% | 0.8% |
| bigtooth maple | 36 | 25% | 0.53% | 24% | 3% | 0.02% | 0.2% |
| aspen | 127 | 3% (Utah 10%) | 0.11% (Utah 0.33%) | 7% | 5% | 0.07% (Utah 0.21%) | 0.4% |
| Gambel oak | 154 | 8% | 0.12% | 3% | 3% | 0.06% | 0.4% |
| mountain mahogany | 28 | 11% | 0.11% | 7% | 0 | 0 | 0 |
| spruce-fir | 59 | 3% | 0.03% | 1% | 0 | 0 | 0 |
| lodgepole | 43 | 0 | 0 | 0 | 2% | 0.02% | 0.2% |

**These are lower bounds.** Almost no record is under 3% (22 of 55,139), so a plant with 1 or 2% on a subplot is missing. If every subplot without a record hid 2%, fir would come to about 2.7% (derived: 1.06 + 0.83 x 2). It cannot reach a carpet either way.

| Quantity | Value | Status |
|---|---|---|
| Grape cover where recorded, fir types | mean 6.3 to 7.5%, median 5%, max 35% | measured, same plots |
| Subplots occupied when a plot has grape, Douglas fir | 1.8 of 4 | measured: patches of tens of metres |
| Grape elevation, 5 / 50 / 95% of Wasatch records | 1,777 / 2,265 / 2,728 m | measured |
| Plots with grape by elevation, 1,370-1,830 / -2,130 / -2,440 / -2,740 / above | 19 / 11 / 12 / 11 / 2% | measured (forest without pinyon-juniper) |
| Rose elevation, 5 / 50 / 95% | 1,890 / 2,472 / 3,078 m | measured, forest plots only; it goes down to the valley streams (USU: 3,500 to 7,500 ft) |
| North-facing (mean cosine of aspect), plots with / without | grape 0.17 / 0.12, rose 0.32 / 0.12 | measured; rose from 17 plots only |
| Height layer of the rose, Utah | 45 records at 0.6 to 1.8 m, 42 under 0.6 m | measured: under trees it is a low plant |
| Height layer of the grape, Utah | 285 of 285 under 0.6 m | measured |

## Woods' rose

| Quantity | Value | Status, source |
|---|---|---|
| Height | 0.2 to 2 (3) m; 0.6 to 1.5 m | measured: [NRCS plant guide](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_rowou.pdf); [USU range plants](https://extension.usu.edu/rangeplants/shrubs-and-trees/rose-woods) |
| Height used, 10% / mean / 90% | 0.5 / 1.0 / 1.6 m | estimate inside those ranges |
| Crown width over height | 1.2 | estimate from two winter photos (1.7 and 0.8) |
| Canes | reddish-brown to gray, straight or slightly curved prickles | NRCS, USU |
| Canes per m2 of crown | 25 | **estimate**; no count found that could be opened |
| Cane diameter at the ground | 7 mm at 1 m height | **estimate** |
| Leaflets | 5 to 7 (11), 1.5 to 3 (4) cm, toothed toward the tip | measured, NRCS |
| Whole leaf | 7.5 x 4.5 cm | derived: 3 pairs 1.6 cm apart, a 2.3 cm end leaflet, side leaflets 2.2 cm |
| Leaf area index of a crown | 2.0 | **estimate** (0.0013 m2 per leaf gives 1,500 leaves per m2, 60 per cane) |
| Flower | petals 1.5 to 2.5 cm, so 3 to 5 cm across; pink to lilac; few in a cluster | measured, NRCS; width derived |
| Flowering in Utah, 10 / 50 / 90% of records | day 144 / 172 / 200 (median 21 June) | measured: 152 [iNaturalist](https://api.inaturalist.org/v1/docs/) records marked flowering, all elevations |
| Hips | red, 5 to 12 mm wide, stay through the winter | measured, NRCS |
| Fruiting records, median | day 256 | measured, iNaturalist, 130 records |
| Leaves turned, share of records marked for leaf colour | mid-September 25%, October 45%, mid-November 50% | measured, iNaturalist, 125 records from September to November |
| Half turned, half fallen | day 290, 305 | estimate from that |
| Autumn colour | about half yellow, the rest orange to red | **estimate** from 16 Utah photos looked at: plain orange-red is wrong here |
| Leaf, reflectance / transmittance | .063 .097 .031 / .097 .127 .004 | measured, Nootka rose, [measured-optics.md](../measured-optics.md) |
| Cane, petal, hip, autumn leaf colours | see code | **estimate**, no spectrum found |
| Share of riparian shrub canopy | 0.12 | **estimate**. NRCS: "commonly a dominant species on riparian and wetland sites"; Utah has 5 cottonwood plots, none with rose |

## Creeping Oregon grape

| Quantity | Value | Status, source |
|---|---|---|
| Height | 15 to 30 cm; to 20 cm; 2 to 20 cm, rarely 60 | measured: [SDSU](https://openprairie.sdstate.edu/nativeplant/327); [Arizona Extension](https://yavapaiplants.extension.arizona.edu/mahonia-repens); [Wikipedia](https://en.wikipedia.org/wiki/Berberis_repens). [USU](https://extension.usu.edu/cwel/native-creeping-barberry.php) says 15 to 60 cm (garden plants) |
| Height used | 17 cm mean | estimate inside them |
| Leaf | 10 to 30 cm; to 25 cm | measured, Wikipedia; Arizona Extension |
| Leaflets | 5 or 7, sometimes 3; 2 to 6 cm by 1 to 3 cm; 3 to 7 by 1 to 3 cm | measured: Wikipedia; [KPU](https://plantdatabase.kpu.ca/PlantPrint/mare); SDSU |
| Teeth | 6 to 24, spine-tipped (KPU: 15 to 43) | Wikipedia citing Flora of North America, which refused us |
| Flowers | racemes 4 to 10 cm (KPU 3 to 8) of 10 to 50 yellow flowers | Wikipedia, KPU |
| Berries | blue, waxy, 6 to 10 mm (KPU 8 to 11) | Wikipedia, SDSU, KPU |
| Flowering in Utah, 10 / 50 / 90% | day 88 / 116 / 151: **late March to end of May**, median 26 April | measured, 329 iNaturalist records |
| Berries, 10 / 50 / 90% | day 144 / 214 / 277 | measured, 199 records |
| Plants with coloured leaves, by month | Jan 61, Feb 55, Mar 26, Apr 13, May 20, Jun 13, Jul 9, Aug 18, Sep 19, Oct 25, Nov 38, Dec 40% | measured, 954 records. Observers favour colour: an upper bound |
| Share of leaves that are red | a quarter of that in deep shade, all of it in the open | **estimate**; sun as the cause: Wikipedia citing Winger 1996 |
| Shoots per clump, spacing on the runner, leaves per shoot | 3 to 8, 7 to 17 cm, 3 to 5 | **estimate** from photos |
| Ground one clump hides | 0.080 m2 | derived: 1,200 clumps of the form seen from above |
| Clumps in a drift, share of ground in drifts | 0.84 per m2, 0.16 | derived: 0.84 x 0.16 x 0.080 = 1.07%, the fir plots; 0.16 is the share of subplots with it (0.169 and 0.145) |
| Leaf, reflectance / transmittance | .089 .125 .042 / .110 .142 .004 | measured, tall Oregon grape (*Berberis aquifolium*), measured-optics.md. *M. repens* is duller and bluer: no spectrum |
| Red winter leaf | .085 .040 .032 | **estimate** |

Not found: cane counts of a rose thicket, patch size of either clone, any spectrum of petals, hips, berries or red leaves. The FEIS reviews, Flora of North America, and Mauk and Henderson 1984 (northern Utah habitat types, with cover tables) refused automated reading: they are the first place to look by hand.

## Wiring

Rose, collector `col-shrubs`:
1. `WOODS_ROSE` into the kinds table; replace `#[path = "../kinds.rs"] mod kinds; use kinds::*;` by `use crate::kinds::*;`.
2. With 64 slots a kind under 1.6% gets none: outside riparian cells the rose rounds to zero, as measured. Do not round it up.
3. Creek banks, lane `canyon`, `streamside.rs`, among the plants of the 1.1 m lattice, after a rose entry in the broadleaf table (all estimates):
   `Niche { species: WOODS_ROSE, cover: 0.12, dist: [1.0, 3.0, 22.0, 28.0], above: [0.4, 0.8, 5.0, 9.0], top: [2800.0, 3100.0], height: (0.5, 1.6), bar: 0.2 }`
4. `ROSE_HIPS` is a second accent for leafless crowns.

Grape, collector `col-herbs`:
1. `MARE11` into `SPECIES`, `mod forms { pub mod spec; pub mod oregon_grape; }`.
2. In `build_window`, multiply by `bloom` only for species that die back; for `MARE11` use 1 and hide petals out of bloom.
3. Mesh: three variants of `clump` and `leaf` (`Form::Fern` in the entry is a stand-in). Colour per leaf: `red_u8 < red_q8(day, open)`; far: `mean_reflectance_on`, `cover`.
4. `Mixed Conifer` also names the aspen-conifer communities: test `Aspen` first, as `habitat()` does.
