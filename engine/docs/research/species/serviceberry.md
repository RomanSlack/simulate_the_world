# Serviceberry: Saskatoon (*Amelanchier alnifolia*, AMAL2) and Utah (*A. utahensis*, AMUT)

Form: `layers/shrubs/src/forms/serviceberry.rs` (`SASKATOON`, `UTAH`). The two hybridize and are hard to tell apart even in the hand ([FEIS alnifolia][fa], [FEIS utahensis][fu], [Montana][mu]), so split numbers are weaker than numbers for the genus.

**Measured**: the source gives it, or it was counted from the records named. **Derived**: the sum is shown. **Estimate**: judgement.

## What the engine draws now

Nothing of its own. `shrubs` gives every crown that is not sagebrush or rabbitbrush the oak and maple form: 4 crooked stems, 11 leaf masses, lobed leaves of 11.5 by 7.5 cm, oak colour, scaly bark (`near.slang`, kind 0). No bloom, no fruit. Largest errors where serviceberry grows, in order: no white bloom in May, leaves 3 to 5 times too long, 4 crooked stems instead of a sheaf of 10 or more.

## Where it grows

| quantity | Saskatoon | Utah | kind | source |
|---|---|---|---|---|
| elevation in Utah (m) | 1,220 to 2,900 | 900 to 2,750 | measured | [FEIS alnifolia][fa], [FEIS utahensis][fu] |
| elevation of local records, 5 / 50 / 95% (m) | 1,451 / 2,049 / 2,652 (n 123) | 1,424 / 1,818 / 2,561 (n 239) | measured, biased to trails | [iNaturalist][in] research grade, 39.9 to 41.98 N, on the Copernicus 30 m model |
| `elev_m` | 1300, 1750, 2450, 2900 | 1000, 1450, 2100, 2750 | derived: outer from FEIS, inner from the 25th and 75th percentile of the records | |
| slope side: mean north part of the downhill direction | +0.10 (n 88) | -0.06 (n 180) | measured, weak | same records |
| `north` | 0.1 | -0.2 | estimate; Utah does well on southwest exposures and takes drier sites | [FEIS utahensis][fu], [PLANTS][pu] |

Genus share of the shrub canopy without sagebrush, from `layers/ecology/data/composition.csv` (its woody entries without conifers, aspen, cottonwood and *Artemisia*). Production share is read as cover share. Codes such as "other shrubs" stay in the total.

| community | genus | derived from | Saskatoon | Utah |
|---|---|---|---|---|
| oak | 0.055 | SSURGO 0.053 and 0.056 | 0.020 | 0.035 |
| maple | 0.034 | mean of SSURGO 0.059 and FIA cover 0.009 | 0.020 | 0.015 |
| mahogany | 0.030 | SSURGO 0.025 and 0.031 | 0.005 | 0.025 |
| sagebrush slopes | 0.030 | SSURGO 0.013 to 0.053, AIM cover 0.026 (61 plots), FIA 0.038 (21 plots) | 0.010 | 0.020 |
| riparian | 0.043 | SSURGO 0.041 and 0.061 | 0.030 | 0.013 |
| other | 0.040 | SSURGO 0.02 to 0.05, FIA 0.040 aspen (31 plots), 0.073 mixed conifer (8 plots) | 0.030 | 0.010 |

The split is an **estimate**: SSURGO lists nearly all of it as AMAL2, but local records are 68 to 81% Utah below 2,100 m, 62% to 2,300 m and 35% from 2,300 to 2,500 m.

## Size and stems

| quantity | Saskatoon | Utah | kind | source |
|---|---|---|---|---|
| height, whole range (m) | 1 to 8; Montana 1 to 4 | 1 to 4; generally 2 to 4; Montana 1 to 2 | measured | [FEIS][fa], [Montana][ma]; [FEIS][fu], [PLANTS][pu], [Montana][mu] |
| height of measured plants (m) | mean 3.78 (north Idaho); 2.3 and 3.2 unburned (central Idaho) | 1.0 to 2.0 (6 plants, Nevada, 2,290 m) | measured | FEIS |
| height in Colorado foothills | to about 4.6 m, upright | to about 1.8 m, intricately branched | measured | [SW Colorado][sw] |
| `height_m` 10% / mean / 90% | 1.2 / 2.4 / 4.0 | 0.9 / 1.7 / 2.9 | estimate inside those ranges | |
| crown width at height (m) | 1.25 at 3.78; 1.40 at 1.83; 1.34 at 1.62; 1.28 at 1.34 | up to 4.5 at up to 4 to 4.5 tall | measured (Saskatoon: Fish Creek means, Idaho, first pair unburned, others after fires) | [FEIS][fa], [FEIS][fu] |
| `width` over height | 0.64: mean of 1.32 m / height over the height range | 0.90 | derived; Utah estimate, upper bound is 1.0 | |
| stems from the base | about 10 (6 to 14) | about 14 (8 to 19) | **estimate** from a few whole-bush photos | count per mature plant: not found |
| new sprouts after top-kill | mean 78 a plant, 112 to 149 at Fish Creek | not found | measured, but not mature stems | [FEIS][fa] |
| stem radius over height | 0.006 | 0.006 | estimate; largest stems 5 in (0.13 m) thick at 12 ft | [SW Colorado][sw] |
| spreading | rhizomes, thickets and clumps | root crown, sprouts less common | measured | [FEIS][fa], [PLANTS][pu] |
| leaf area index of a crown | 2.5 | 1.8 | **estimate**, not found | specific leaf area 9.37 mm2/mg ([FloraVeg][fv]) |

## Leaf, flower, fruit, bark

| quantity | Saskatoon | Utah | kind | source |
|---|---|---|---|---|
| leaf length (cm) | 2 to 5 | 1 to 3; 1.0 to 2.7; to 3.8 | measured | [Montana][ma]; [Montana][mu], [SW Colorado][sw], [USU range][ur] |
| `leaf_m` | 3.5 x 2.7 cm | 2.1 x 1.7 cm | estimate; width from photos | |
| margin | toothed on the upper part, 2 to 20 teeth a side | toothed on the upper part | measured | [OSU][os], [Montana][mu] |
| hair | sparse, pale bloom below | woolly below, fine hair above | measured | Montana |
| flowers in a cluster; petal (mm) | 5 to 15; 8 to 18 | 3 to 6; 5 to 10 | measured | Montana |
| fruit (mm) | 5 to 10, purple-black | 5 to 10, reddish to purple-black | measured | Montana, [USU][us] |
| bark | smooth, reddish then grey | ash-grey, smooth, furrowed when old | measured (words) | Montana, [USU][us] |
| bark colour | 0.180 / 0.160 / 0.140 | same | estimate near `bark_maple`; no spectrum | `measured-optics.md` |

**Leaf colour (derived).** There is no *Amelanchier* spectrum in the CABO, USGS or ECOSTRESS files used by `measured-optics.md`. So it was measured against cherry: in local iNaturalist photos in bloom, median lit leaf over median white petal, each photo in linear light, then the ratio to the same number for chokecherry, whose relatives' leaves CABO measured (0.066 / 0.093 / 0.039). Petals of the two genera are taken as equally white, and phone cameras as treating both alike.

| | photos | luminance / cherry | G/R / cherry | B/G / cherry | reflectance |
|---|---|---|---|---|---|
| Saskatoon | 25 | 1.06 | 1.004 | 0.94 | 0.070 / 0.099 / 0.039 |
| Utah | 43 | 0.94 | 0.90 | 1.10 | 0.067 / 0.085 / 0.039 |
| chokecherry | 40 | 1 | 1 | 1 | (0.066 / 0.093 / 0.039) |

One standard error is about 0.06 in luminance (0.10 Saskatoon), 0.04 to 0.055 in G/R, 0.10 in B/G. So Saskatoon is **not** distinguishable from cherry, and Utah is duller, not paler. The brief's dull blue-green is not confirmed: these are leaves in May, and July leaves in the photos look bluer but have no white beside them. Transmittance: cherry's for Saskatoon, scaled and cut 15% for Utah's thicker leaf (estimate).

**Bloom cover.** One whole Utah bush in full bloom: 4 to 11% of the crown is lit petal, by threshold. Close-ups: medians 9% (Saskatoon) and 14% (Utah) of petal plus leaf; shaded petals are missed. `accent_share` 0.15 is an estimate above those counts. The leaves are already half out, so the bush is speckled white over green, not a white ball. Petal 0.60 / 0.60 / 0.55: estimate. Ripe fruit does not change the crown's colour from afar.

## Calendar

Dated research-grade iNaturalist records, 39.3 to 41.98 N, on the Copernicus 30 m model, straight line fit; all years together, so the spread holds year to year differences too.

| event | day at 1,800 m | days per 100 m | spread (sd) | n |
|---|---|---|---|---|
| Saskatoon in flower | 138.3 (18 May) | +4.0 +- 0.6 | 11.8 | 33 |
| Utah in flower | 127.8 (8 May) | +3.6 +- 0.7 | 15.6 | 39 |
| Saskatoon in fruit (any stage) | 205.4 (24 July) | +4.4 +- 0.7 | 15.7 | 34 |
| Utah in fruit (any stage) | 199.7 (19 July) | +5.0 +- 1.4 | 23.3 | 20 |
| coloured leaves, both | 273.5 (30 September) | -2.1 +- 2.0 | 30.6 | 12 |

| `ShrubKind` days at 1,700 m | Saskatoon | Utah | kind |
|---|---|---|---|
| bloom | 127 to 141 | 117 to 131 | derived: fitted day, 2 weeks long ([FEIS][fa]: mass event of about 2 weeks) |
| first leaves, full leaf | 116, 154 | 106, 144 | derived: 11 days before and 27 after first bloom (mid dates, Montana and Yellowstone calendar in [FEIS][fa]) |
| half turned | 275 | 275 | derived from the 12 records; the autumn lane's oak fit gives 275.5 there |
| half fallen | 300 | 300 | estimate: the middle of the autumn lane's oak leaf fall |

Autumn colour: Saskatoon mostly yellow with some red leaves, Utah orange-tan going brown (20 local photos; [USU range][ur] says brown). Values are estimates: Saskatoon 80% aspen-like yellow and 20% red leaf.

## Wiring (for col-shrubs)

1. `src/lib.rs`: `pub mod forms { pub mod serviceberry; }`, and in the form replace the two `kinds` lines by `use crate::kinds::*;`.
2. Kind list: `forms::serviceberry::SASKATOON, forms::serviceberry::UTAH`.
3. Days: `day_shift(kind, elevation)` gives the shift of spring and of autumn. A single shift for all kinds should be +3.8 days per 100 m in spring.
4. Optional: `crown_width(kind, h)`. Saskatoon crowns stay about 1.3 m wide at any height, which `width` alone cannot say.
5. `plant`, `outline`, `season`, `spray`, `mean_size` and `mean_colour` are there if stems, vase or bloom get their own path.

## Not found, not opened

Mature stem count, stem angle, leaf area index, leaf and petal spectra, bark spectrum. Flora of North America, eFloras and NHMU refused the request, so nothing is cited from them. Brown (1976) has weight equations by stem diameter; only its abstract was read.

[fa]: https://research.fs.usda.gov/feis/species-reviews/amealn
[fu]: https://research.fs.usda.gov/feis/species-reviews/ameuta
[ma]: https://fieldguide.mt.gov/speciesDetail.aspx?elcode=PDROS05010
[mu]: https://fieldguide.mt.gov/speciesDetail.aspx?elcode=PDROS050E0
[pu]: https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_amut.pdf
[sw]: https://www.swcoloradowildflowers.com/White%20Enlarged%20Photo%20Pages/amelanchier.htm
[us]: https://extension.usu.edu/forestry/tree-identification/other-trees/utah-serviceberry
[ur]: https://extension.usu.edu/rangeplants/shrubs-and-trees/serviceberry-utah
[os]: https://landscapeplants.oregonstate.edu/plants/amelanchier-alnifolia
[fv]: https://www.floraveg.eu/en/taxon/overview/Amelanchier%20alnifolia
[in]: https://api.inaturalist.org/v1/observations
