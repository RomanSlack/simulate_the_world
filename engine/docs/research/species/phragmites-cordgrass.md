# Common reed and alkali cordgrass in the Great Salt Lake marshes

Subjects: common reed (*Phragmites australis*), as the native subspecies *americanus* and as the introduced lineage that covers the shore today, and alkali cordgrass (*Spartina gracilis*, SPGR, now also *Sporobolus hookerianus*), native. Form in code: `layers/wetland/src/forms/phragmites_cordgrass.rs`.

**M** measured (the source gives it), **D** derived (sum shown), **E** estimate (judgement, no source). Lettered sources were opened, except where the row says "extract": then only a search engine's extract was read.

## Which reed: a project rule decides the picture

The binding rule is a world without introduced species: `docs/research/03-earth-data-salt-lake-valley.md` says "No invasive Phragmites haplotype", and `ecology/introduced_species_count` = 0 is a test. So **the default here is the native reed at 1 % of the marsh**, not the reed wall a visitor sees today. The introduced lineage is in the table and the code as data, because every modern photo of the shore shows it (`refs/wetland/PXL_20250914_*`, Farmington Bay). Showing it needs the owner's decision (ADR). Judge the marsh against those photos with this in mind: the tall brown-plumed wall in their foreground is the introduced reed.

## Cover share

| Quantity | Value | Basis |
|---|---|---|
| Reed, share of the marsh area, Bear River refuge, 1937 | **1 %** | M, [a] (Williams and Marshall 1938), an estimate by its authors; before the invasion was known. **Code, native: 1 %** |
| Introduced reed, dense stands, share of the lower Bear River refuge, July 2023 | **7 to 8 %** (2,000 to 2,300 of 30,125 acres; the area holds open water and mud too) | M, [b]. **Code, today: 7.5 %** |
| Share of all land in 38 properties, 2012 survey of managers | mean 8 %, median 4 %, 0.03 to 46 %; duck clubs at the lake 14 % | M, [c], reported by managers, not mapped |
| Area around the lake | at least 23,000 acres by 2011 (93 km^2) | M, [d]; about 30,000 acres is an assumption in [e] |
| Introduced share of all reed in the watershed | over 90 % | M, [d], [e] |
| Share of the vegetated marsh alone, today | not found; higher than the shares above, which include water and mud | the thesis with the map (Long 2014, USU) refused automated reading |
| Cordgrass, share of the wet saline meadow | not found; code 5 % | E |

Reed grows in patches, not as a thin mix. Patches at the lake grow by 0.09 to 0.35 of their size per year, mostly by runners (M, [f]). The native lineage has the larger clones on average (M, [g], no sizes given). Patch size: not found. Code: round clones with ragged edges, native 4 to 16 m in radius, introduced 10 to 40 m, cordgrass 3 to 12 m (E).

## Where

| Quantity | Reed | Cordgrass |
|---|---|---|
| Water over the bed | Rocky Mountains: from 2 feet above to 2 feet below the surface; Manitoba: not where summer water is over 0.5 m (M, [a]). Code -0.6 to 0.5 m | wet meadow, moist to wet soil (M, [h]). Code -0.6 to 0.05 m (E) |
| Salt | best 0 to 5,000 ppm; none above 26,000 in Connecticut; up to 45,000 tolerated (M, [a]). Code: full to 5,000, none from 26,000 mg/l | "often saline soils" (M, [h]); limit not found, code full to 10,000, none from 30,000 (E) |
| Elevation | | 4,000 to 6,500 feet (M, Utah, [h]) |

## Shoots

| Quantity | Native reed | Introduced reed | Cordgrass |
|---|---|---|---|
| Live per m^2 | Delta Marsh, Manitoba 44.7 (D: 17.5 without + 27.2 with plume, M, [a]); **Fish Springs, Utah 1981, mean of nine plots 52, 30 to 92** (M, [a], lineage not stated). Code 30 to 60 | "upwards of 60 stems per square yard" = 72 (M, [d]). Code 52 to 92 | not found; code 120 to 260 (E) |
| Standing dead per m^2 | not found, fewer than in introduced stands (M, [i]). Code 10 to 24 (E) | not found, "dense" ([i]). Code 40 to 80 (E) | not found; code 50 to 110 (E) |
| Height, m | **Fish Springs unburned, end of season 1.90, 2.18, 2.47** (M, [a]); up to 12 feet (M, [i]). Code 1.5 to 2.9 | "often over ten feet", "more than 15" (M, [j]); 15 to 18 at most (M, [i]). Code 2.6 to 4.2 | 0.15 to 0.91 (M, [h]); 0.40 to 1.00 (Barkworth, extract). Code 0.45 to 0.90 |
| Stem at the base, mm | 5 to 15 (M, [a]); 5.2 and 6.6 at Delta Marsh (M, [a]). Code 5 to 8 | code 7 to 12 (E, inside 5 to 15) | not found; code 2.0 to 3.5 (E) |
| Leaves per shoot | 14 on shoots with a plume (M, Delta Marsh, [a]). Code 12 to 16 | same | not found; code 4 to 6 (E) |
| Leaf length, m | 0.10 to 0.60 (M, [a]). Code 0.20 to 0.40 | same; code 0.25 to 0.50 | up to 0.30 (M, [h]). Code 0.15 to 0.30 |
| Leaf width, mm | 20 to 40 (M, New England, [k]); 10 to 60 (M, [a]). Code 18 to 30 | code 20 to 36 | under 6.4 (M, [h]); 2.5 to 8 (extract). Code 2.5 to 6.0 |
| Leaf angle from the stem | not found; 35 to 70 degrees, tips hanging (E, from our photos) | same | 10 to 35 degrees (E) |
| Shoots with a head | 61 % (D: 27.2 of 44.7) | same | not found; code 30 % (E) |
| Head | 15 to 35 cm (M, [k]); 17 cm mean (M, Delta Marsh, [a]); "thin and few branched" (M, [i]). Code 15 to 30 cm by 4 to 8 cm | 15 to 50 cm (M, [a]); "full" ([i]); 6 to 15 cm wide (Kew, extract). Code 20 to 40 by 6 to 12 cm | 5 to 25 cm with 2 to 10 spikes (M, [h]); spikes 1.5 to 8 cm, pressed to the stem (extract). Code 3 to 9 spikes of 2 to 5 cm |

## Year

| Day | Native reed | Introduced reed | Cordgrass |
|---|---|---|---|
| First shoots | 15 April (E); 26 May in Manitoba (M, [a]) | same | early May (E); "late spring" (M, [h]) |
| Growth | June height is 60 % of the final one: 132 of 218 cm (D, Fish Springs, [a]); full on 1 August (E) | same | full mid July (E) |
| Flowers | July to September, Intermountain West (M, [a]); code plumes from 24 July to 18 August (E) | same; purple in flower, light brown in seed (M, [j]) | from July (M, [h]) |
| Yellowing | from mid August, plain by early September (M, Minnesota, [i]) | green until the first hard frost (M, [i]); code 12 October (E) | early September (E) |
| All straw | 15 October (E) | 15 November (E) | mid October (E) |
| Winter | leaves and sheaths fall, bare glossy stems, fewer plumes (M, [i]) | sheaths and plumes stay (M, [i]) | straw stands (E) |

The native reed yellows two months before the introduced one: in a September view it is a yellow patch in a green marsh.

## Colour (linear Rec.709)

No reed or cordgrass spectrum was found: every value here is an estimate leaning on `measured-optics.md`.

| Part | Value | Leaning on |
|---|---|---|
| Native leaf | 0.111 / 0.147 / 0.056 | `grass_wet_meadow` (reed canarygrass and bluejoint, M) |
| Introduced leaf | 0.086 / 0.117 / 0.061 | `leaf_cattail` (M); "darker bluish-green" ([i]) |
| Cordgrass leaf | 0.111 / 0.140 / 0.060 | `grass_wet_meadow`, a little greyer |
| Yellowed native leaf | 0.260 / 0.205 / 0.070 | "yellow tone" ([i]) |
| Stem, native | 0.120 / 0.060 / 0.035 | "chestnut-red", glossy ([i]) |
| Stem, introduced and cordgrass | 0.110 / 0.125 / 0.060 | "dull, typically green" ([i]) |
| Plume in flower, in seed | 0.110 / 0.075 / 0.060, 0.200 / 0.135 / 0.080 | "purple", "light brown" ([j]); brown on 14 September in our photos |
| Straw, first winter, older | 0.295 / 0.201 / 0.100, 0.221 / 0.159 / 0.081 | `cured_grass_clean`, `cured_grass_golden` (M for grass) |

## Sources

- [a] FEIS, *Phragmites australis*: https://research.fs.usda.gov/feis/species-reviews/phraus (duck nests and 1 % cover: Williams and Marshall 1938; Fish Springs fires of 1981 and Delta Marsh as cited there)
- [b] Utah Geological Survey, Survey Notes, Bear River refuge: https://geology.utah.gov/map-pub/survey-notes/mapping-and-modeling-phragmites-at-the-bear-river-migratory-bird-refuge/
- [c] Kettenring, Garvie, Hazelton and others, 2012 land manager survey, report to USFWS: https://ecos.fws.gov/ServCat/DownloadFile/161806
- [d] Utah Geological Survey, Glad You Asked: https://geology.utah.gov/map-pub/survey-notes/glad-you-asked/glad-you-asked-how-is-the-ugs-helping-manage-invasive-phragmites/ (the 93 km^2 of Long and others 2017 is an extract)
- [e] Utah FFSL, Phragmites strategy, November 2024: https://ffsl.utah.gov/wp-content/uploads/GSL-Phragmites-Strategy-Overview-and-Reduction-in-water-depletions.pdf
- [f] Life on the edge, abstract: https://digitalcommons.usu.edu/aggieair_pubs/17
- [g] Kettenring and Mock 2012, abstract: https://digitalcommons.usu.edu/wild_facpub/1445
- [h] USU Extension, alkali cordgrass: https://extension.usu.edu/rangeplants/grasses-and-grasslikes/alkali-cordgrass.php
- [i] MNPhrag, guide to native and non-native reed, University of Minnesota: https://www.lccmr.mn.gov/projects/2013/finals/2013_06a-17_mn_phrag_identification_guide.pdf
- [j] Wild About Utah: https://wildaboututah.org/phragmites-utahs-grassy-invader/
- [k] Go Botany, *Phragmites americanus*: https://gobotany.nativeplanttrust.org/species/phragmites/americanus/

Refused or down: Flora of North America, Kew GrassBase, NRCS site descriptions (503), the PDF of Long 2014.
