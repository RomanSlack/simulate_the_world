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
