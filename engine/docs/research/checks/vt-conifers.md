# Second check of the six conifer tables

Written 2026-12-25 by `vt-conifers`. Tables: `docs/research/species/` on `swarm/sp-subalpine-fir` (0a6be7999), `-engelmann-spruce` (fa021560b), `-white-fir` (535f35739), `-douglas-fir` (a13f26aa6), `-limber-pine` (e779f714b), `-junipers` (c409231ea). No engine build and no render was made.

Marks: **ok** I opened the source and number, unit and species agree. **recounted** I computed it again from the FIA files with my own script. **wrong** with the right value. **not opened** the source did not load here. HTML pages were read through a page reader that returns quotes; PDFs were converted to text and read.

## Wrong or misleading, worst first

| table, form | says | should be | why |
|---|---|---|---|
| douglas-fir, `NEEDLE_R` | .067 / .090 / .035 | .047 / .070 / .015, or keep the engine's .058 / .080 / .031 | `kind.rs` wants reflectance **without gloss** and `shoots.slang` adds `spec` and `sheen`. The value is the raw mean of two spectra that contain the gloss. `measured-optics.md`: "take 0.02 off each channel first" |
| limber-pine, `needle_refl` | .082 / .107 / .042 | .062 / .087 / .022 | same. `needle_under` rests on it: .095 / .120 / .065 to .075 / .100 / .045 (still an estimate) |
| junipers, `CROWN_LAI` | 5.6 from 2.04 m2/kg, *J. monosperma* | 4.9 from 1.80 m2/kg | the same paper gives the right species: "J. osteosperma (18.0 cm2 g-1) determined as part of this study" (Grier et al. 1992). 5.6 x 1.80 / 2.04 |
| engelmann-spruce, `OVER_FIR` | tall spruces 1.4 to 1.8 times the tall firs | 1.2 for trees over 12.7 cm DBH | recounted. 1.4 to 1.8 is the 90th percentile of all stems over 1.8 m, where the fir has many more saplings that pull its percentile down. See below |
| `height_m` of fir, spruce, limber pine | percentiles over **records** | by stems: fir 8.2 / 13.4 / 21.0, spruce 7.9 / 14.0 / 23.8, limber pine 5.5 / 9.5 / 15.2 | white fir and Douglas-fir are weighted by stems per area, these three are not. Both are right counts of different things; the engine places stems |
| subalpine-fir, `needle_m` .018 | "area 12% high at most" | 20% high as the shader draws it; .015 meets the measured 0.0334 m2 per m | 2,020 x 0.93 x .018 x .0014 x .85 = .0402. The test checks `needle()`, not `KIND` |
| subalpine-fir, tree islands | stem counts and densities given as the fir's | they are fir **and spruce** together | Walters and Smith 2012 studied both species (read as a search summary only) |
| subalpine-fir, groups in closed forest | fir groups, 30% (E) | open question | Holtmeier and Broll: in the middle of the ecotone "and in the closed forest, clonal groups of P. engelmannii are dominant (>80%)". The table quotes only the 65% for fir |
| douglas-fir, seed cones | 4 to 7 cm in "FEIS and Gymnosperm Database" | the second says 3 to 7 cm | harmless, `cone_m` .055 fits both |
| douglas-fir, `needle_under` .080 / .106 / .060 | not in the table | an estimate, unmarked | differs from the engine's .066 / .092 / .060 without a reason given |

### Spruce over fir

Live trees with a measured height, twelve Wasatch counties, weighted by stems per area, 50 / 90% (m):

| elevation (m) | spruce over 12.7 cm | fir over 12.7 cm | ratio | ratio, all stems over 1.8 m (the table's) |
|---|---|---|---|---|
| 2,600 to 2,800 | 20.4 / 28.0 | 13.7 / 20.7 | 1.49 / 1.35 | - / 1.39 |
| 2,800 to 3,000 | 14.6 / 22.9 | 13.1 / 19.8 | 1.11 / 1.16 | 1.93 / 1.45 |
| 3,000 to 3,200 | 13.1 / 22.3 | 11.6 / 17.7 | 1.13 / 1.26 | 1.46 / 1.44 |
| 3,200 to 3,500 | 11.3 / 17.7 | 11.0 / 14.9 | 1.03 / 1.19 | 1.47 / 1.81 |

So a rule that multiplies every canopy spruce by 1.45 makes it too tall next to the firs, unless saplings come from the same draw. The table's own height numbers are right: all eight pairs of its "FIA" columns came out the same in my count.

## Wired differently from the form (`swarm/col-trees` 681d9fcec, `stand/src/shoots.rs` `habit`; both corrected there in d1e64dd15)

| species | wired | form | effect |
|---|---|---|---|
| white fir | `rise: 0.8` with angles 45 / -5 | exponent 3 (`boughs()`, `t.powi(3)`) | boughs at mid crown rise 24 degrees instead of 1. The sources want level layers: "diverging from trunk at right angles" (Gymnosperm Database), "flat, horizontal sprays" (FEIS). The table's Wiring section does not mention the exponent |
| Douglas-fir | `rise: 0.8` | 1.3 (`tz.powf(1.3)`) | 25 degrees at mid crown instead of 18 |

Fir (0.8) and spruce (1.6) carry their forms' own exponents. The other wired crown numbers equal the forms, spruce width left out on purpose.

**Douglas-fir's bough angle against its source.** The table uses only the first factor of the equation in Weiskittel et al. 2007 (table 5: BA = (92.2171 - 7.2944 HT/DBH) x (1 - exp(...))^exp(0.0146 BD), residual 16.98 degrees), and calls the top an estimate. The whole equation gives a curve. Degrees above level, for a tree of 18.3 m and 27.1 cm (the mean of one of the paper's data sets), crown from 0.2 of the height, bough thickness 34 mm at the base to 4 mm at the top (assumed), site index 40 m (assumed):

| share of the crown from its base | .125 | .25 | .375 | .5 | .625 | .75 | .85 | .95 |
|---|---|---|---|---|---|---|---|---|
| equation | 7 | 9 | 12 | 17 | 24 | 34 | 46 | 62 |
| form, 2 to 42, exponent 1.3 | 5 | 9 | 13 | 18 | 24 | 29 | 34 | 39 |
| wired, exponent 0.8 | 10 | 15 | 20 | 25 | 30 | 34 | 37 | 40 |

The form is good up to three quarters of the crown; the last quarter should stand steeper. Limits: coastal plantations, not var. *glauca*; at site index 35 the middle rises by 6 degrees more, and the Wasatch lies far below the paper's sites; table 5 prints branch height where equation 3 and the text need depth into the crown, and I used depth.

**Spruce's drooping middle rests on one tree.** Both photographs were looked at. The chords of -30 and -26 degrees at mid crown fit 119917896, an old tree in a yard beside a house. The mountain tree, 38885382, carries those boughs about level with the tips turned up (0 to +10 by my eye). -30 at the base suits old valley trees, not every spruce.

## Confirmed

| species | value | how |
|---|---|---|
| subalpine fir | heights 8.8 / 14.0 / 22.6, tallest 37.8 m, n 3,023 | recounted |
| | timberline 3,505 m, belt 2,743 to 3,353 m, 14 to 30 m tall, 30 to 61 cm; crop classes and "every 3 years"; cone dates; krummholz 1 to 2 m; layering "of minor importance" | ok, Silvics |
| | needles 11 to 25 x 1.25 to 1.5 mm; boughs "stiff, whorled at right angles"; bark | ok, but in the Gymnosperm Database: Flora of North America refused the request (403). It gives cones as 5 to 12 x 2 to 4 cm for the whole species, the table 5 to 10 x 3 to 3.5 |
| | "often droop and extend down to the ground" | ok, FEIS |
| | clonal groups 60 to 70% (abstract over 70%), fir 65%, layers about 1 m away, 80 stems on 16 m2, 15 living stems up to 5.5 m, 7 to 13 cm | ok, Holtmeier and Broll 2017, PDF text |
| | islands 9 to over 120 stems, 1.8 per m2; mats 2 to 18, 0.5 per m2; cones 95% and 32.7% | search summary of the abstract only; the +- values not seen |
| Engelmann spruce | heights 8.2 / 14.9 / 26.5 (n 1,793), by belt 15.8 / 26.5, 14.3 / 22.9, 11.6 / 18.3; crown ratio 70 / 90 / 99; elevation 2,444 / 3,048 / 3,426 | recounted |
| | 14 to 40 m, cones 2.5 to 6.3 cm, ripe August to early September, does not prune well | ok, Silvics. The 38 to 76 cm is the "average stand diameter", not the dominants' |
| | needles 16 to 30 (35) mm, cones 3 to 7 (8) cm; bark scales, whorls, about 1 inch; crowded on the upper side | ok, Gymnosperm Database and both Utah State pages |
| | Brown 1978: all 23 height and width pairs in the test, fit 0.320 h^0.587, equation 09305 over measured 1.32 / 1.18 / 1.43 | ok, scanned text; fit computed again (.3198, .5875) |
| | flag trees bare for 1.0 to 1.5 m, flag mats 1.5 to 2 m high and over 6 m long, mats under 1.5 m and up to 5 m | ok, Hansen-Bristow and Ives 1985, PDF text |
| white fir | heights 7.3 / 13.1 / 21.9, tallest 37.8 m, median elevation 2,380 m | recounted (crown ratio 70 / 90 / 98 against 66 / 90 / 98) |
| | needles (2) 4 to 6 cm x 2 to 3 mm, 7 to 18 rows, cones 7 to 12 x 3 to 4.5 cm, whorls of 4 or 5, crown with age, bark ratio .890 and .867 | ok, Gymnosperm Database, USDA Plant Guide, Virginia Tech, FVS `bratio.f` |
| | reflectance .088 / .117 / .083 | sums right to 2%; its blue rests on one blue spruce |
| Douglas-fir | heights 9.1 / 15.2 / 24.1 by stems, n 2,682, crown ratio 50 / 80 / 95 | recounted |
| | Utah 1,525 to 3,050 m; bark 13% of the diameter, 2.5 cm at 30, 6 cm at 60; needles 15 to 35 and 10 to 30 mm; "level branches and slightly drooping twigs"; 30 to 37 m at 200 to 300 years | ok, FEIS, Gymnosperm Database, Silvics |
| | outline .2405, .558, widest at .30 | ok, Silva Fennica: beta 1.2405 and 1.5580, less 1 |
| | bare inner crown .3 of the radius at the base | ok, figure 3 of Weiskittel et al. (1.0 to 1.7 of about 4 m) |
| limber pine | heights 6.4 / 11.3 / 16.5, n 201, tallest 21.6 m | recounted |
| | needles 4.0 cm, 12.5 bundles per cm, 14.4 cm of twig with needles, 1.33 cm a year, 8.6 years, 45% clumps (22 to 73) | ok, all means computed again from tables 4 to 6 of Schoettle and Rochelle. All from trees of 5 to 7 m with one stem |
| | needles 3 to 7 cm x 1 to 1.5 mm, cones 7 to 15 cm, champion 18.6 x 14.6 m, 244 cm | ok, Gymnosperm Database |
| junipers | heights JUOS 2.4 / 3.7 / 5.5; JUSC2 3.7 / 6.1 / 9.1 (plots since 2000) | recounted |
| | leaf, twig and berry sizes of both; habit of JUSC2 | ok, Gymnosperm Database, Silvics |
| | Miller et al. 1981: crown 2.5 / 3.4 / 4.1 / 6.1 m, foliage and dead wood shares; foliage 2.3 to 3.0 kg per m2 of crown | ok, scanned text, one height unreadable |
| | reflectance .136 / .134 / .069 | arithmetic ok. The sample is "Juniper bush with berries" from Colorado, *Juniperus sp.*, needles, stem and berries together (USGS OFR 03-395, search summary): browner than leaves alone |

Colours: needle reflectances of fir, spruce and white fir lie in or just under the measured range once the gloss is off. Covers are all below 1. Cone dates fit 2,100 to 3,000 m.

## Not opened

Flora of North America (403), the Walters and Smith abstract itself (no address), Bechtold 2004, Sanchez et al. 2016, Alexander's cone tables beyond the web page. Not checked: iNaturalist photographs, contact-sheet photographs of white fir, the Olympus lidar numbers, FVS crown widths, FIA damage codes, aspect shares, FIA stem counts of junipers.

## Tests

All tests of the six forms pass on pod 7 with `rustc --test` (subalpine fir 9, Engelmann spruce 8, white fir 8, Douglas-fir 11, limber pine 7, junipers 7). Then each of 14 fields of `KIND` was made 1.3 times larger (whole numbers plus 1), one at a time, and the tests run again:

| form | caught | missed |
|---|---|---|
| subalpine fir | width, needle_m, needles_per_m | height_m, profile, whorl_m, per_whorl, angle_top, angle_base (-10 to -13), missing, dbh_over_h, needle_refl, needle_trans, cone_m |
| Engelmann spruce | height_m, width, profile, angle_top, cone_m | whorl_m, per_whorl, angle_base (-30 to -39), missing, dbh_over_h, needle_m, needles_per_m, needle_refl (needle_trans: the linker crashed) |
| white fir | profile, whorl_m, per_whorl, angle_top, angle_base, needle_refl | height_m, width, missing, dbh_over_h, needle_m, needles_per_m, needle_trans, cone_m |
| Douglas-fir | profile, per_whorl, angle_top, needle_refl | height_m, width, whorl_m, angle_base (only 2 to 2.6), missing, dbh_over_h, needle_m, needles_per_m, needle_trans, cone_m |

Limber pine and the junipers were not finished: the pod was too busy, their runs were stopped after 6 and 2 minutes.

So the tests hold the **functions** (tree, boughs, groups) to the table, but much of `KIND`, which is what the collector copies, is held by nothing. Read by eye, `KIND` equals its table in every field the table names. `forms_match` in `near.rs` then holds the engine to `KIND` for crown numbers, not for `habit`, colours or cones: that is how the two exponents slipped through.

Tests that compare a form with its own output, and so prove consistency only: mean areas of subalpine fir groups, `MEAN_AREA`, `MEAN_FILL` and the fitted far colour of Douglas-fir, `far()` of limber pine, `TOP_FILL` of the junipers, `hang_share` of the spruce. Their authors say so in most cases.
