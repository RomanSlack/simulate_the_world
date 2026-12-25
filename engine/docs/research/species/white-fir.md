# White fir (*Abies concolor* var. *concolor*, ABCO), Wasatch canyons

Written 2026-12-24 by sp-white-fir. Form: [`layers/trees-conifer/src/forms/white_fir.rs`](../../../layers/trees-conifer/src/forms/white_fir.rs). **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (my judgement). FIA means my own count over the local FIADB files (`raw/ecology/fia`), live trees of twelve Wasatch counties, as in `trees-conifer/tools/fia_crowns.py`. No render was made for this file.

## Where, how big, how fast

| quantity | value | kind | source |
|---|---|---|---|
| height, stems over 12.7 cm DBH, 10 / 50 / 90% | 7.3 / 13.1 / 21.9 m, weighted by stems per acre (n = 1,166) | M | FIA |
| tallest | 37.8 m; 99% 29.3 m | M | FIA |
| DBH, all live trees with height, 10 / 50 / 90% | 8.9 / 25.9 / 53.3 cm; largest 104 cm (n = 1,310) | M | FIA |
| DBH over height | .0137 / .0198 / .0302; overtopped trees .0143, dominant .0254 | M | FIA, [crown-allometry](../crown-allometry.md) |
| elevation of plots, trees over 12.7 cm, 1 / 10 / 50 / 90 / 99%, highest | 1,761 / 2,024 / 2,380 / 2,563 / 2,743, 2,807 m | M | FIA |
| height growth since breast height, 10 / 50 / 90% | .072 / .158 / .275 m a year (n = 726); 20 to 50 years old .204, over 120 years .120 | M | FIA, (height - 1.37 m) / breast-height age |
| crown radius | .391 h^.58 m | D | crown-allometry (FVS equation at FIA trees) |
| crown ratio (uncompacted) | 66 / 90 / 98%; open-grown 98%, dominant 95%, codominant 90%, overtopped 78.5% | M | FIA |
| company, 192 plots with white fir | Douglas fir on 56%, aspen 43%, Gambel oak 34%, bigtooth maple 26%, subalpine fir 14%, spruce 4% | M | FIA |
| shade | "classified as shade tolerant, more so than most of its mixed conifer associates" | M | [Silvics](https://research.fs.usda.gov/silvics/white-fir) |

**Young trees under other canopies** (M, FIA; stems of 1 inch DBH and more; the plot's canopy is the species with the most basal area):

| under | plots | with white fir | stems per ha where present, 10 / 50 / 90% | height, 10 / 50 / 90% |
|---|---|---|---|---|
| Gambel oak | 335 | 15 (4.5%) | 15 / 30 / 314 | 2.8 / 9.4 / 18.2 m |
| bigtooth maple | 133 | 6 (4.5%) | 15 / 52 / 296 | 6.9 / 11.0 / 21.1 m |
| aspen | 408 | 21 (5.1%) | 15 / 124 / 534 | 3.4 / 13.0 / 19.6 m |

Six maple plots and few saplings (8, 2, 16 tallied): the maple row and all low heights are weak. With seedlings counted, white fir is on 5.7, 6.0 and 6.6% of these plots. So the picture is rare groups that stand above the oak, not a sprinkle everywhere.

## Crown

| quantity | value | engine | kind | source |
|---|---|---|---|---|
| boughs per whorl | 4 or 5, "short and stout" | 4 to 5 | M | [USDA Plant Guide](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_abco.pdf) |
| whorl spacing | one whorl a year, so .158 m in the median tree; `whorl_m` .23 (mean gap = .82 x .825 x `whorl_m`) | .40, which is the 90th percentile of growth | D | FIA; one whorl a year: genus habit, seen only as a search excerpt of the Gymnosperm Database |
| boughs between whorls | none | 3 per whorl | E | photos 11, 14, 21 |
| outline z^a (1 - z)^b | a .205, b .766; half height .84, widest at .21 | .137, .745 (subalpine fir's) | E | my reading of photos 9, 11, 21: rms .052, against .065 for the engine's. Planted trees |
| tip slope | .5 (photos .47, .51, .74 m per m) | .4 | E | same |
| bough angle | "diverging from trunk at right angles, the lower often spreading and drooping in age"; 45 deg at the top, -5 at the base | 30, -2 | E | quote: layer README (Flora of North America); angles from photos 11, 21 |
| lower layers | above the 8 youngest whorls all alive; below, one whorl in 3 surely, the others 25% | missing .15 | E | photo 11 shows a dozen layers over the lower two thirds |
| side twigs | opposite pairs, 50 to 62 deg, one flat plane, pairs 6 to 10 cm apart | alternate, 5.6 cm, 46 to 62 deg | E | photo 14 |
| form with age | "Young trees are conical. Older trees develop a dome-like crown." | | M | [Virginia Tech](https://dendro.cnre.vt.edu/dendrology/Syllabus/factsheet.cfm?ID=94) |

## Needles, cones, bark

| quantity | value | engine | kind | source |
|---|---|---|---|---|
| needle length | (2 to) 4 to 6 cm, subsp. *concolor*; used .052 (the shader draws .72 to 1.14 of it: 3.7 to 5.9 cm) | .046 shoots, .055 near.rs | M, D | [Gymnosperm Database](https://www.conifers.org/pi/Abies_concolor.php) |
| needle width | 2 to 3 mm; used 2.5 | 2.2 | M, D | same |
| arrangement | "mostly 2-ranked"; *concolor* "strongly upcurved to erect on all except weak, shaded shoots"; comb .80 | .55 | M text, E number | same; [Wikipedia](https://en.wikipedia.org/wiki/Abies_concolor) |
| needles per m of twig | 800 to 900; keep 850 | 850 | E | my count on photos 6 and 8 with a needle of 5 cm as scale. No published count found |
| wax | upper side glaucous with about 12 (7 to 18) rows of stomata, lower 4 to 8 rows each side; "silvery blue-green both above and below" | | M | Gymnosperm Database; Virginia Tech |
| reflectance, green Sierra sprays | .110 .137 .070 (10 to 90%: .093 .116 .057 to .140 .168 .094; n = 18) | | M | [measured-optics](../measured-optics.md), ECOSTRESS |
| **reflectance, upper** | **.088 .117 .083** (blue .050 without wax) | .066 .090 .055 | D | Sierra sprays - .02 gloss + wax (-.004, -.001, +.033) = blue spruce - Engelmann spruce, one splib07 sample each |
| **reflectance, lower** | **.120 .148 .107** | .080 .106 .080 | D | the same from the 90th percentile |
| transmittance | .017 .025 .001 (balsam fir) | .012 .028 .008 | M, proxy | measured-optics |
| mean over a crown, before shadows | .101 .130 .093 (`MEAN_REFL`) | | D | 70% upper sides (E), brightness spread of the 18 spectra |
| cones | 7 to 12 x 3 to 4.5 cm, upright, olive green to brown; "usually in the uppermost crown"; from age 40; ripe in September, then they fall apart | 6.3 to 9.4 x 2.6 cm | M | Gymnosperm Database, Silvics, USDA Plant Guide |
| bark colour, old | .129 .102 .074 (n = 2) | .150 .138 .120 | M | measured-optics |
| bark, young | "smooth, whitish-gray, and occasionally blistered with resin vesicles" | | M text | USDA Plant Guide; no spectrum found |
| bark thickness | 5.5% of the diameter: 1.65 cm at 30 cm DBH, 3.3 cm at 60 cm (Douglas fir 6.65%) | | D | [FVS Utah `bratio.f`](https://github.com/USDAForestService/ForestVegetationSimulator/blob/main/ut/bratio.f): inside over outside diameter .890 (Douglas fir .867) |
| furrow depth at 30 cm DBH | .008 m, half the bark | up to .020 | E | |
| onset of furrows | not found; the engine's 18 to 34 cm DBH stands | | | |

Photos are numbered by my contact sheet (Wikimedia Commons, viewed only, never read by the engine): 6 "Abies concolor (22)", 8 "(7)", 9 "(cultivated)", 11 "20060624", 14 "Jodła kalifornijska 2019-05-29 02", 21 "cultiveted poland". All are planted trees, some may be the Sierra form.

## White fir or Douglas fir?

Colour first: white fir is about 1.5 times as bright in green as the engine's Douglas fir and has twice its blue against green (.71 to .39). The Douglas fir numbers are the engine's; no single-needle spectrum of it was found.

- **50 m:** level layers of flat sprays with needles brushed up, nothing hanging; Douglas fir has boughs all along the stem that sag and turn up.
- **500 m:** colour and brightness, then a slightly slimmer upper crown (.84 against .94 of the widest at half height) and a skirt nearer the ground (crown ratio 90 against 80%). Width is no cue.

## Wiring (for col-trees)

- `near.rs` `CONIFERS[WHITE_FIR]`: `profile: (0.205, 0.766)`, `whorl_m: 0.23`, `angle_top: 45.0`, `angle_base: -5.0`, `needle_m: 0.052`; `tint` = `MEAN_REFL` over the stand's needle optics, or keep the ratio to Douglas fir.
- `shoots.rs` `grow`: no boughs between whorls for white fir (`for k in 0..n + 3` becomes `0..n + between`, `between` 0). Without this keep `whorl_m` at .40, or the tree gets 70% more shoots.
- `shoots.rs` `specs()[1]`: `s([0.088, 0.117, 0.083], [0.120, 0.148, 0.107], [0.017, 0.025, 0.001], 0.052, 0.0025, 850.0, 1.10, 0.80, [0.129, 0.102, 0.074], [0.16, 0.14, 0.08], [0.16, 0.17, 0.09], 0.0)`.
- Cones of white fir: length .07 to .12, radius .019, none from November to June.
- Optional, more work: `boughs()` in place of the whorl loop (layers that thin out downward), `laterals()` in place of alternate twigs, `understory()` for white fir among oak, maple and aspen.

## Not found

Needles per length of twig, shoot silhouette, bough counts or angles measured on white fir, crown outline (Biging and Wensel 1990 has it; only the abstract was reachable), a spectrum of the Rocky Mountain form, bark colour of young trees, FEIS (the site refused the request).
