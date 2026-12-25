**Not for the Natural Present (ADR 0004); kept as reference only.**

# Mown bluegrass lawn and irrigated alfalfa: measured table

Agent `sp-lawn-alfalfa`, 2026-12-25. Form in code: `layers/grass/src/forms/lawn_alfalfa.rs`.
Marks: **M** measured or stated by the source, **D** derived (sum shown), **E** estimate (my judgement).
Web pages were read through a page reader that quotes them. The Arizona, Texas, Kansas State, Davis and turf PDFs were read as text on the pod; the Ningxia numbers are my own means over the authors' spreadsheet. "Extract" means a search result quoted it and the document itself refused to open: a cross-check, never proof.

## Neither belongs in the world as it stands

[ADR 0004](../../decisions/0004-baseline-epoch.md) (accepted) asks for the natural world of about 1800 to 1840. Kentucky bluegrass is on the exclusion list of [03-earth-data](../03-earth-data-salt-lake-valley.md), `ecology/data/species.csv` marks both `POPR` and `MESA` (alfalfa) as introduced, and the ecology README leaves out irrigated fields. So **nothing here may be wired into the default world**. It is ready for a present-day mode, which needs a new ADR that a human accepts. It also says what a visitor who compares with a photo of today sees: where the photo has a flat, closed, dark green lawn or a hay field, the engine has open, half cured bunchgrass steppe. That difference is intended, and no colour or cover of the steppe should be tuned against such a pixel.

## Mown Kentucky bluegrass lawn

| Quantity | Value | Mark | Source |
|---|---|---|---|
| Mowing height, Utah | 2 to 4 in (51 to 102 mm) | M | [USU basic turfgrass care](https://extension.usu.edu/yardandgarden/research/basic-turfgrass-care) |
| Same, northern Utah | at least 2.5 to 3 in (64 to 76 mm); the last mowing of the year 1.5 in (38 mm) | M | [USU northern Utah calendar](https://extension.usu.edu/yardandgarden/research/northern-utah-turfgrass-management-calendar) |
| Height before the next mowing | at most 1.5 times the cut: never take off more than a third | D from M | same two pages |
| Mowing season, northern Utah | March to November | M | USU basic care |
| Days between mowings | 5 to 9 | E | |
| Watering | every 6 days in April, 4 May, 3 June, 2 July, 3 August, 6 September, 10 October | M | USU calendar |
| Unwatered in summer | takes on a golden colour, dormant, recovers when it cools | M | USU basic care |
| Leaf area index, cut at 2 in | 2.3; unmown 5 to 7 | M (Madison 1971, quoted) | [Hull 2000, TurfGrass Trends](https://archive.lib.msu.edu/tic/tgtre/article/2000jan1a.pdf) |
| Leaf area, cut at 7.62 against 3.81 cm | 50 to 91 % more (bluegrass and a hybrid) | M | [Lee and others 2011, Crop Science 51](https://www.k-state.edu/turf/docs/bremer/remote-sensing/Lee_et_al_2011.pdf) |
| Leaf area index at 70 mm | 2.8 to 3.1 | D: 2.3 x (70/50.8)^0.585 to 0.934, the powers that give 1.5 and 1.91 per doubling | |
| Tillers, bred cultivars cut at 3.2 cm | 20 and 23.3 per in^2 = 31,000 and 36,000 per m^2 | M | [USPP4704](https://patents.google.com/patent/USPP4704), [USPP4698](https://patents.google.com/patent/USPP4698) |
| Leaves per tiller | 3.5 and 3.8 | M | same |
| Width of the second leaf | 2.7 and 2.1 mm; flag leaf 4.8 and 4.9 mm | M | same (USPP4698 gives "2.1 mm" for the second leaf without the word width) |
| Tillers in a home lawn at 64 to 76 mm | not found. The patent counts with 45 mm of visible blade would give a leaf area index above 9, four times Madison's: they are dense young plots. The form is held to the leaf area: 20,000 blades, about 5,700 tillers per m^2 | D | |
| Tips | all cut square at one height: a level plane, no seed heads | E, from what mowing does | |
| Stripes | grass lies away from the mower, alternate passes 0.53 m wide | E (the common 21 in deck) | |
| Green leaf | 0.095 / 0.130 / 0.053, transmittance 0.096 / 0.126 / 0.000 | M | [measured-optics.md](../measured-optics.md), Kentucky bluegrass, 6 leaves |
| Dormant leaf | 0.295 / 0.201 / 0.100 (clean cured grass, other species) | M | measured-optics.md |
| Dates of green-up and browning | not found; E: green from 1 to 20 April, brown from 5 November to 10 December at 1,400 m, a quarter stays green | E | |

## Irrigated alfalfa

| Quantity | Value | Mark | Source |
|---|---|---|---|
| Cuttings a year, North Logan, Utah | 4 (2 in the planting year), at early bud to early bloom, mean mid bud | M | [USU variety trial 2011-2014](https://extension.usu.edu/crops/research/irrigated-alfalfa-variety-performance-2011-2014-north-logan-utah.php) |
| Share of the year's hay per cutting | 29, 29, 25, 16 % | M | same |
| Stubble | 3 in (76 mm) | M | same; [Wisconsin](https://cropsandsoils.extension.wisc.edu/articles/the-long-and-short-of-alfalfa-cutting-height) also 3 in |
| First cutting done, Utah 2024 | 2 June 6 %, 9 June 39 %, 16 June 54 %, 30 June 88 % | extract | NASS Utah Crop Progress |
| Second | 19 July 2020 50 % (5-year mean 51), 2 August 2020 80 % (81), 25 August 2024 95 % | extract | same |
| Third | 25 August 2024 43 %, 13 September 2020 86 % (85), 26 September 2021 95 % | extract | same |
| Fourth | 13 September 2020 20 % (31), 18 September 2022 10 % (34), 26 September 2021 32 % (56) | extract | same |
| So the median field is cut | 15 June, 21 July, 28 August, end of September | D, from the four rows above | |
| Days between cuttings | 36, 38, 32 | D | |
| First growth lasts, Idaho | 75 days (10 + 30 + 25 + 10), so green-up is about 1 April | M, D | [FAO 56, table 11](https://www.fao.org/4/x0490e/x0490e0b.htm) |
| Height when cut | 1st 81 cm, 3rd 53 cm (Fargo); 71 to 74 cm (Arizona, best yield); 70 cm (FAO 56) | M | [NDSU](https://www.ndsu.edu/agriculture/ag-hub/plant-height-determinant-harvesting-alfalfa), [Arizona az2003](https://extension.arizona.edu/sites/extension.arizona.edu/files/pubs/az2003-2022.pdf) |
| Same, irrigated, Ningxia, 38.6 N, 1,120 m, 4 cuts | 1st 84 and 76, 2nd 87 and 83, 3rd 76 and 86, 4th 63 and 55 cm (2017, 2018) | M | [dataset](https://github.com/im1robot/leaf-area-and-leaf-area-index), [paper](https://www.frontiersin.org/journals/plant-science/articles/10.3389/fpls.2024.1290920/full), watered plots, n = 16 per date |
| Used for Utah | 80, 80, 72, 55 cm | E, between the two rows above | |
| Regrowth, 3rd growth 2017 (cut about 28 June) | 4 July 11 cm, 10 July 30, 17 July 54, 24 July 76, 31 July 76 | M; the cutting day is D, from the last sample before it | Ningxia |
| First growth 2018 | 20 April 16 cm, 27 April 27, 4 May 41, 11 May 60, 18 May 76 | M | Ningxia |
| Leaf area index against height | 11 cm 0.62, 30 cm 1.98, 54 cm 4.34, 76 cm 5.4 to 6.0, 87 cm 5.98; as a line 0.070 x (height in cm - 3) | M; line D | Ningxia |
| Same elsewhere | highest 5.16 (Michigan, first cutting, 24 in tall) | M | [Fuess 1963](https://d.lib.msu.edu/etd/25201/FULL_TEXT/view) |
| Ground hidden by leaves, from above | leaf area index 0.3: 12 %, 1.9: 50 %, 3.7: near 100 % | M | [Davis 1981](https://alfalfasymposium.ucdavis.edu/+symposium/proceedings/1981/81-44.Pdf) |
| First week after cutting | no net growth | M | same |
| Stems | 55 per ft^2 = 592 per m^2, 11 per plant, so 54 plants per m^2 | M, D | Arizona az2003 |
| Stem diameter | 1.4 to 3.9 mm, mean 2.5; to 4 mm | M | Ningxia; [Flora of Williamson County, Texas](https://w3.biosci.utexas.edu/prc/K12/pdf/Medicago%20sativa) |
| Leaf | 3 leaflets, petiole 5 to 20 mm | M | Texas flora |
| Leaflet | 5 to 30 x 2 to 13 mm (Texas); median 21 x 10 mm, 10 to 90 %: 11 to 31 x 6 to 17 mm, mean area 161 mm^2, n = 22,000 (Ningxia) | M | both |
| Leaves per stem | 17 at 76 cm, one every 4 to 5 cm | D: 5.1 x 10^6 / (3 x 161 x 592) | |
| Flowers | raceme 10 to 40 mm, 8 to 25 flowers of 8 to 10 mm, violet to purple | M | Texas flora |
| How much blooms | almost nothing before the cut (mid bud); fields cut late show purple | D from the USU stage | |
| Leaf colour | "olive to blue-green" | M words | [Minnesota Wildflowers](https://www.minnesotawildflowers.info/flower/alfalfa) |
| Leaf reflectance | 0.075 / 0.108 / 0.044, transmittance 0.09 | **E**: between box elder and cottonwood of measured-optics.md. The LOPEX93 library holds alfalfa leaves, but its files did not download tonight | |
| Stem, hay, stubble, petals | 0.105 / 0.135 / 0.060; hay 0.20 / 0.19 / 0.09 fresh, 0.26 / 0.20 / 0.10 dry; stubble 0.24 / 0.19 / 0.10; petals 0.20 / 0.10 / 0.36 | E | |
| Hay on the field | 4 days in windrows 1.4 m wide every 4.3 m | E | |

## What the height and the cutting date do to the picture (output of the form)

Median field at 1,400 m, cut on day 167. Colours are linear Rec.709 from straight above, before light, soil and litter in the gaps included.

| Days after the first cutting | Height | Leaf area index | Ground hidden | Colour |
|---|---|---|---|---|
| 1 | 7.6 cm stubble | 0 | 0 | 0.182 / 0.149 / 0.087, a third of it windrows of hay |
| 5 | 9 cm | 0.4 | 0.22 | 0.147 / 0.124 / 0.076 |
| 10 | 20 cm | 1.2 | 0.45 | 0.126 / 0.120 / 0.067 |
| 15 | 34 cm | 2.2 | 0.65 | 0.109 / 0.116 / 0.059 |
| 20 | 50 cm | 3.3 | 0.79 | 0.096 / 0.114 / 0.054 |
| 35 | 79 cm | 5.3 | 0.92 | 0.085 / 0.112 / 0.049 |

So red falls by half in five weeks and green by a quarter: a cut field is tan, then olive, then the darkest green of the valley. On any day from mid June to mid August about a quarter of the fields were cut within the last ten days, so neighbours differ by up to 70 cm and by the whole colour range. Lawn, watered: leaf area index 2.9 at 70 mm, 0.74 of the ground hidden, 0.113 / 0.127 / 0.060 from late April to early November; 0.178 / 0.150 / 0.075 on 26 November.

## What the tests hold (8 tests, run on the pod, all pass)

- Lawn leaf area 2.32 at 2 in (Madison 2.3) and 1.77 times as much at 76 as at 38 mm (Lee 1.50 to 1.91); no blade ends above the cut; painted blades give the far leaf area and cover within 3 % at 38, 70 and 100 mm.
- Share of 5,000 fields cut against ten NASS figures: nine within 5 points, the tenth 13 points (19 % on 2 June, Utah 2024 had 6 %); the fourth cutting inside the spread of the years.
- Heights at cutting 78, 79, 72, 50 cm and the regrowth of Ningxia; leaf area index within 0.8 of the plots.
- Painted leaflets give the far leaf area within 4 % and the far cover within 3 % at six heights.
- **Does not agree:** the form hides 0.17, 0.60 and 0.82 of the ground at leaf area index 0.3, 1.9 and 3.7; Davis measured 0.12, 0.50 and near 1. The cover curve is fitted to the form's own leaves, so it holds far to near and does not prove either.
- The first version failed three tests (lawn leaf area 15 % too high, tufts leaving holes, cover curve too low) and was changed.

## If a present-day mode is ever accepted (withdrawn for col-herbs, wire nothing)

`layers/grass/src/forms/spec.rs` is the unchanged copy from col-herbs. Nothing in the engine changes as long as no profile names these plants.

```rust
// layers/grass/src/species.rs, SPECIES: append
lawn_alfalfa::POPR,
```

- **Lawn near:** draw `blade(addr, seed, i, height_mm, brown)`, not the engine's blade: random leaf lengths look like a meadow. The minimum is to clip every blade at `lawn_height_mm` with a square tip. Tufts stand edge to edge in 8 cm squares (156 per m^2, 20,000 blades), eight times the clumps and many times the blades of today's steppe. Not timed. Beyond a few metres a surface with `lawn_reflectance` and `lawn_far` cover is enough. `mower_pass` gives the side to which the blades lie: add it to `az`.
- **Alfalfa near:** not a grass blade and not a rosette. It needs a mesh of its own: `stem` (594 per m^2) with `leaf` (three leaflets each), 10,600 leaves per m^2 at full height. Merge stems per crown from about 5 m.
- **Alfalfa far:** a level canopy at `growth(..).shoot_mm`, colour `alfalfa_reflectance`, cover `alfalfa_cover`. One `field` address per field; the field outlines need a land cover source, which this lane does not supply.
- `STUBBLE_MM`, `windrow` and `HAY` draw the four days after a cutting; no bales.
- **Missing:** a measured alfalfa leaf spectrum (LOPEX93, EcoSIS), tiller density and green-up dates of a Utah lawn, the NASS sheets themselves, dates of drying hay.
