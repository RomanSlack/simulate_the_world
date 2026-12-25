# Ferns: bracken and the rock ferns of the Wasatch

Species agent `sp-ferns`, 2026-12-25. Form: `layers/flowers/src/forms/ferns.rs`.
**M** measured (the source gives it), **D** derived (sum shown), **E** estimate (judgement).

## What the engine draws today

No bracken and no rock fern. `PTAQ` is a row in `layers/ecology/data/species.csv` and nothing reads it for drawing. Lane `canyon` has one fern, lady fern (*Athyrium filix-femina*) as a streamside herb in `trees-broadleaf`. That is a different plant (a shuttlecock on wet banks) and stays there.

Which layer: **bracken** in `flowers` (knee to hip high herb in patches). **Rock ferns** also use the `flowers` mesh, but their places come from cracks, and `flowers/src/place.rs` refuses ground steeper than about 42 degrees. So the crack owner (`terrain-micro`, lane `cliffs`) should call `on_crack`; until then they can stand at boulder feet and on gentle rocky ground. Neither belongs in `micro-plant` (one leaf seen from under 10 cm) or `shrubs` (woody).

## Which species are recorded here

GBIF records with coordinates inside 40.2 to 41.3 N, 112.1 to 111.3 W, read 2026-12-24 [1]. "Aspect" and "elevation" use only places with a stated position error of 60 m or less, on the 30 m Copernicus terrain (D). "Against the land" divides by how common that aspect is at the same heights.

| Species | Records | Places | Elevation 5 / 50 / 95 % (m) | Aspect |
|---|---|---|---|---|
| bracken, *Pteridium aquilinum* | 236 | 74 | 1,495 / 2,013 / 2,479 | no preference (NW to E 51 %, land 49 %) |
| brittle bladderfern, *Cystopteris fragilis* | 160 | 34 | 1,642 / 2,265 / 3,040 | **north: 3.7 x the land**; NW to E 83 %; south 0 of 29 |
| Brewer's cliffbrake, *Pellaea breweri* | 85 | 20 | 2,133 / 2,942 / 3,195 | **north-east: 3.5 x**; NW to E 78 % |
| Oregon cliff fern, *Woodsia oregana* | 71 | 10 | 1,564 / 1,699 / 2,596 | none seen (10 places) |
| Rocky Mountain cliff fern, *Woodsia scopulina* | 38 | 11 | 2,655 / 2,978 / 3,333 | none seen (11 places) |
| parsley fern, *Cryptogramma acrostichoides* | 122 | 25 | 2,702 / 2,963 / 3,177 | NW to E 79 % |
| slender lipfern, *Myriopteris gracilis* (= *Cheilanthes feei*) | 8 | - | labels 1,647 to 2,042 | - |
| smooth cliffbrake, *Pellaea glabella* | 9 | - | one label, 1,806 | - |
| lace lipfern, *Myriopteris gracillima* | **0** | - | - | - |

So: both cliff ferns are recorded, and they split by height (*oregana* in the foothills, *scopulina* near the crest). **Lace lipfern is not recorded.** The cliffbrake that matters is *P. breweri*. Parsley fern is recorded more often than either cliff fern and is not in the form (no opened source for its sizes): it is the first one to add. Records follow trails and collectors, so they are no density.

Rock kind, from words on the labels (M, small numbers): bladderfern granite 18, limestone 8, quartzite 2; Oregon cliff fern quartzite 4, granite 3; Rocky Mountain cliff fern granite 2; cliffbrake limestone 6, dolomite 1, quartzite 1; parsley fern granite 5, limestone 1, quartzite 1. "Shaded" is on 36 of 160 bladderfern records.

## Bracken

| Quantity | Value | Unit | Kind and source |
|---|---|---|---|
| stand type | aspen with bracken "overwhelmingly" dominant below; Wasatch Range between Salt Lake City and Heber City, 1,800 to 2,600 m, mid slope, two thirds facing east, mostly sandstone soils | - | M [2] p. 59 |
| share of aspen stands | 2 + 1 (with serviceberry) on both Wasatch-Cache (387 stands) and Uinta (236) | % | M [2] App. C |
| canopy cover in those stands | 56, in 100 % of stands | % | M [2] App. table |
| yearly herb growth there | 1,762, over 90 % forbs, mostly bracken | kg/ha | M [2] p. 60 |
| elevation in Utah | 1,676 to 2,438 | m | M [3] |
| patch width | about 30 x 30 ("100 feet x 100 feet") at one Wasatch place, 2,134 m; form: mean 35, 14 to 64 | m | M (one label) [1]; range E |
| rhizome growth in the first year; system after two years | up to 2.17; over 1.8 wide | m | M [3] |
| rhizome growth later; longest main rhizome (England, Watt, as quoted) | 0.3 to 0.9 a year; 27 | m | M [5] |
| height of the canopy | mature stand 1.06, advancing edges 0.59 to 0.65, slow edges 0.89 to 0.91 (England) | m | M [4] p. 77 |
| height, northern California (same variety) | 0.5 to 0.6 | m | M [5] |
| "fronds often 1 m or more, little to no vegetation beneath" | a Wasatch label, 2,332 m | - | M [1] |
| form: heart of a patch 0.65 to 1.00, rim 0.6 of that | mean 0.83 | m | E, between the above |
| frond length, sun / shade | 0.68 / 0.96 | m | M [6] |
| leaf area of a frond, sun / shade | 898 / 1,259 | cm2 | M [6] |
| blade length | 35 to 98, mean 54.6 (sd 14.7) | cm | M [7] subsp. *pinetorum* |
| stalk length | 29 to 91, mean 48.7 (sd 16.9) | cm | M [7] |
| pairs of pinnae | 6 to 13, mean 8.9 (sd 1.2) | - | M [7] |
| lowest pinna / second pinna | 38.2 (24 to 54) / 31.3 (16 to 46): ratio 0.82 | cm | M [7], ratio D |
| lowest pinna, width | 28.7 (17 to 40) | cm | M [7]; the form has about 26 |
| blade | broad triangle, held nearly level, bowed rachis, lowest pair longest, pinnae at an acute angle | - | M [7]; "nearly horizontal" [8] |
| fronds per m2 | 6 to 10 (*pinetorum*), 10 to 15 (*aquilinum*) | 1/m2 | M [7] |
| fronds per m2, clear-cuts in northern California | 0.6 to 4.1 | 1/m2 | M [5] |
| fronds per m2, English moor, 31 May | 8 to 35 | 1/m2 | M [4] table 2 |
| fronds per m2 for the 56 % cover | **10** | 1/m2 | D: 5,000 frond pairs per 1,000 m2 of the form, rasterised from above, cover 0.560 |
| pairs of pinnules on a main pinna; angles 65 to 50 degrees; blade rise 43 to 63 degrees at its base, bowing over by 35 | 14 | - | E, from local photographs [1] |
| live leaf | 0.074 / 0.104 / 0.038, transmittance about the same | linear | E: **no fern spectrum found**; middle of the measured broadleaves (`measured-optics.md`) |
| turned, golden | 0.36 / 0.225 / 0.055 | linear | E, between yellow aspen leaf and cured grass |
| dead, copper brown | 0.21 / 0.115 / 0.050 | linear | E: `dead_pine_needles` 0.202 / 0.110 / 0.049 stands in |

The subspecies in [7] is not ours (*pubescens*). It was chosen because its form (level, broadly triangular, lowest pair longest) is what the Wasatch photographs show, and because its frond length (stalk plus blade 1.03 m) agrees with [6].

### Autumn: not one night

Fronds are killed by frost [3], but dated Wasatch photographs [1] (height from the 30 m terrain) show a slow, mixed turn over about six weeks, from the crest down, with green, golden and brown fronds side by side:

| Date | Height (m) | What it shows |
|---|---|---|
| 12 June 2025 | 2,041 | open fronds |
| 21 June 2026 | 2,137 | open fronds, some croziers still unrolling |
| 18 September 2025 | 2,169 | green, first dead pinnae |
| 2 October 2026 | 2,182 | about half golden and brown |
| 8 October 2024 | 2,300 | carpet under aspen: green, ochre and rust mixed |
| 10 October 2021 | 2,346 | all brown |
| 11 October 2024 | 1,656 | mostly green, golden ones among them |
| 14 October 2021 | 1,397 | green |

Form (E, fitted to the above): half turned on day 280 at 2,300 m, 2.1 days earlier per 100 m higher, 44 days from first to last. Years differ (1 October 2025 at 2,502 m was still mostly green).

**The engine's rule runs the wrong way in autumn.** `flowers::species::bloom` delays every date by 3.3 days per 100 m uphill. That is right for spring. Leaves wither earlier uphill, so the end of `leafy` needs the opposite sign. `cured_q16` does it.

## Rock ferns

| Quantity | bladderfern | Rocky Mountain cliff fern | Oregon cliff fern | Brewer's cliffbrake |
|---|---|---|---|---|
| frond length (cm) | up to 47 M [9]; 7.6 to 36 M [10] | 18 to 40 M [11] | 5 to 25 M [12] | up to 20 to 25, not opened |
| blade (cm) | 6 to 20 x 2.5 to 8 M [9] | 3 to 7 wide M [11] | - | - |
| stalk | 1/3 to 1/2 of the frond M [9] | not found | not found | not found |
| pairs of pinnae | 7 to 15 M [9], 8 to 15 M [10] | 9 to 25 M [11] | 6 to 15 M [12] | not found (form 6 to 11 E) |
| pairs of pinnules | 5 or more M [10] | 7 to 10 M [11] | 3 to 9 M [12] | each pinna a two-lobed mitten |
| outline | widest at or just below the middle, lowest pair shorter M [10] | widest near the middle E | same E | nearly parallel E |
| fronds in a tuft (form) | 4 to 12, mean 8 E | 10 to 26 E | 6 to 18 E | 6 to 20 E |
| place | cracks and ledges, moist, mostly shade M [10] | cliffs, rocky slopes M [11] | outcrops, talus, cracks; part shade to sun M [12] | limestone cracks M [1] |

Frond counts in a tuft are read off a few local photographs.

**Tufts per metre of crack: not found.** Labels say only "common in cracks at bases of granitic boulders", "common throughout cliffs" and "only a few plants scattered". The form uses, at the best site, 0.60 (bladderfern), 0.25, 0.25 and 0.45 tufts per metre, all **E**, times a weight for rock kind (label counts), aspect (table above) and elevation. A crack must be 4 to 150 mm open to hold soil (E). A field count along 20 m of shaded crack would settle it.

## What the tests hold (10 pass, run on the pod with rustc 1.92)

- Bracken over 4,000 fronds: blade 0.549, stalk 0.514, height 0.83 m, 9.5 pairs, second over first pinna 0.82, leaf area 0.129 m2 (source 0.126).
- Rock ferns over 2,000 tufts each: length, pairs and (bladderfern, Rocky Mountain cliff fern) width. A few bladderfern blades reach 9.4 cm wide; the source stops at 8.
- Leaf area is the same whichever level the frond is cut at (within 3 %).
- A bracken stand rasterised from above covers 0.560 at 10 fronds per m2; the far formula says 0.565. Pinnae drawn as single blades need 0.88 of their width for the same cover.
- Patches fill 2.8 % of the ground (target 3 %), 9.1 fronds per m2 over whole patches, 10.9 in their hearts.
- Autumn: mean colour of 4,000 fronds against the far colour, within 3 %, on four days.

## Wiring (collector)

1. `mod forms { pub mod spec; pub mod ferns; }` in `flowers/src/lib.rs`; `Form::Fern` in `species.rs`; append `ferns::PTAQ` first, `ferns::CYFR2` second.
2. Mesh: for each of `fronds(kind, addr, seed)` call `leaflets(&frond(kind, addr, n, seed, canopy_mm), cut)`. `cut` 2 near (about 755 leaflets for a bracken frond), 1 beyond, with `half_w * PINNA_BLADE_WIDTH`. A leaflet has parallel sides for 44 % of its length, then a point. `variant` can be `addr[0]`, with `canopy_mm` 850.
3. Bracken's canopy is level: `scale = 0.92 + 0.16 r` for it, not `0.50 + 0.92 r`; `clump = 1` (runners, not seedlings).
4. Place, simple: `density` 5.0 and `drift_share` 0.03 as they stand. Better: `bracken_plant(face, ci, cj, cell_mm2, seed)` on the same 128-unit cells gives patches with a lower, thinner rim; use its `height_mm` for the scale.
5. Colour: `turned` picks green, `TURNED` or `DEAD` for each frond, `mean_reflectance(day, elevation)` for far views.
6. Rock ferns: `on_crack(joint hash, slot, rock, aspect octant, elevation, opening, seed)` returns the species for each quarter metre of crack.

## Gaps

Not opened: the Fire Effects Information System and Flora of North America pages refused the reader, and so did Jepson. No fern leaf spectrum. No tuft density. No frond counts per tuft. Parsley fern has no form.

## Sources

1. GBIF occurrence search, api.gbif.org, 2026-12-24, box above (herbarium labels and iNaturalist photographs, evaluation only).
2. Mueggler 1988, *Aspen community types of the Intermountain Region*, GTR INT-250: <https://archive.org/download/CAT89906712/CAT89906712.pdf>
3. Utah State University Extension, western brackenfern: <https://extension.usu.edu/rangeplants/forbs-herbaceous/western-brackenfern>
4. Whitehead, thesis on bracken: <https://etheses.whiterose.ac.uk/id/eprint/2506/1/DX177174.pdf>
5. McDonald, Abbott and Fiddler 2003, *Native Plants* 4(1): <https://npj.uwpress.org/content/wpnpj/4/1/52.full.pdf>
6. Baer, Wheeler and Pittermann 2020, *Annals of Botany* 125: 691: <https://par.nsf.gov/servlets/purl/10157422>
7. Zenkteler and Nowak 2019, *Biodiv. Res. Conserv.* 56: 1-12: <https://pressto.amu.edu.pl/index.php/biorc/article/download/biorc-2019-0015/29466/72170>
8. Missouri Department of Conservation, bracken: <https://mdc.mo.gov/discover-nature/field-guide/bracken>
9. New York Botanical Garden, *Cystopteris fragilis*: <https://sweetgum.nybg.org/science/vh/monographs-details/?irn=26162>
10. Minnesota Wildflowers, fragile fern: <https://minnesotawildflowers.info/fern/fragile-fern>
11. New York Botanical Garden, *Woodsia scopulina*: <https://sweetgum.nybg.org/science/world-flora/monographs-details/?irn=4995>
12. Minnesota Wildflowers, Oregon woodsia: <https://www.minnesotawildflowers.info/fern/oregon-woodsia>
