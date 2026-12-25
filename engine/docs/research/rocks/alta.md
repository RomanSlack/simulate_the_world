# Little Willow gneiss, the Alta stock with its baked rocks, and the dikes

Lane `rock-alta`, 2026-12-25. Code: `layers/geology/src/forms/alta.rs`.

**There is no "Alta gneiss".** The gneiss is at the mouth of Little Cottonwood Canyon, 13 km west of Alta, and is the Little Willow
Formation. Alta itself stands on granodiorite (the Alta stock), marble, hornfels, quartzite and moraine. **There is no mapped lava in the
range between the canyons either:** the dark sheets are intrusive dikes.

Status of a value: **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (my judgement).

## Sources, all opened

| Key | Source |
|---|---|
| K80 | Kohlmann 1980, *The Polymetamorphism of the Little Willow Formation*, M.S. thesis, [Univ. of Minnesota](https://conservancy.umn.edu/handle/11299/220216), text read |
| OFR683 | UGS Draper quadrangle, 1:24,000, unit polygons and descriptions of the [UGS map service](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer), layer 2259 (`ZYlw`, `ZYlwa`) |
| PP201 | Calkins and Butler 1943, *Geology and ore deposits of the Cottonwood-American Fork area*, [USGS PP 201](https://pubs.usgs.gov/pp/0201/report.pdf), text read |
| B1977 | John 1991, *Evolution of hydrothermal fluids in the Alta stock*, [USGS Bulletin 1977](https://pubs.usgs.gov/bul/1977/report.pdf), text read |
| S20 | Stearns et al. 2020, *Geosciences* 10, 129, [Alta and Little Cottonwood stocks](https://par.nsf.gov/servlets/purl/10147483), text read |
| MAP | Crittenden 1965 (GQ-378 Dromedary Peak) and Baker et al. 1966 (GQ-534 Brighton), 1:24,000, as scanned by the UGS map service (`MD_24K`); dikes traced by hand on four windows, 43.3 km2 |
| ECO | [ECOSTRESS spectral library](https://speclib.jpl.nasa.gov/), spectra turned into linear Rec.709 with `layers/materials/tools/spectra_to_rgb.py` |

Not opened: Wilson 1961 (Caltech thesis on the Alta stock; the server did not answer), Neff 1962, James 1979, Cook and Bowman 2000.
The legends of GQ-378 and GQ-534 are cropped off the scans: `ind`, `sd`, `ld`, `pd` are read here as intermediate, silicic, lamprophyre
and (unsure) another porphyry, which agrees with the rock names PP201 gives for the same dikes.

## 1. Where it is

| Rock | Place | Area | Status |
|---|---|---|---|
| Little Willow Formation (`ZYlw`, `ZYlwa`; `Xlg`, `Xla` on the 1:100,000 map) | north side of the mouth of Little Cottonwood Canyon to Deaf Smith Canyon, 40.576 to 40.593 N, 111.774 to 111.790 W; a small part south of the creek | 1.42 km2 in the Draper quadrangle, of which amphibolite and chlorite schist 0.29 | M (polygon areas) |
| Alta stock (`ag`, porphyritic core `ap`, `gd` outlier) | Alta to Brighton: Twin Lakes, Mt Wolverine, Millicent, Lake Mary | about 2 km at its widest | M S20 |
| Clayton Peak stock (`cp`), diorite | east of Brighton | not measured | - |
| Contact aureole | around the Alta stock | at most 1.25 km wide | M S20 |
| Dikes | wall rock from Superior Gulch and Alta to Honeycomb and American Fork; fewer in the Little Cottonwood granite (Maybird, Red Pine, White Pine) | see section 4 | M MAP |

Can the state map (SGMC, 1:500,000) tell them apart? Little Willow yes (its own metamorphic unit, our class 7). Alta, Clayton Peak and
Little Cottonwood no (one unit, class 5). Marble no (class 3), dikes no.

**The class-6 "volcanic" cells inside the range are doubtful.** Four patches, 1,150 cells, about 1.7 km2: 40.589 -111.630 (Alta), 40.547 -111.638
(Merrill Flat), 40.646 -111.669 and 40.631 -111.658 (Big Cottonwood). The 1:24,000 map shows no lava at the three I looked at: granodiorite,
quartzite and moraine at Alta; Cambrian to Mississippian beds and moraine at Merrill Flat; small bodies marked `di` with limestone and
moraine at 40.646. They come from the 1:500,000 map itself (UGS `Tov`, `Tmv`, `Tmr`).

## 2. Little Willow Formation

| Quantity | Value | Unit | Status, source |
|---|---|---|---|
| Rocks in order of abundance | gneiss, chlorite-quartz-biotite schist, biotite and muscovite schist, quartzite, thin stretched-pebble conglomerate | - | M OFR683 |
| Amphibolite share of the area | 0.20 | - | D 0.290 / (1.134 + 0.290) km2, OFR683 |
| Exposed thickness; amphibolite thickness | 2000; 100 to 200 (K80: 60 to 250 wide) | m | M OFR683, K80 |
| Foliation, typical rock | strike N 25 E, dip 40 NW: dips toward 295 | deg | M K80 (82 points) |
| Foliation, migmatite beside the granite | strike N 20 E, dip 60 NW: dips toward 290 | deg | M K80 (49 points) |
| Layers in the migmatite | 0.02 to 0.10 average, up to 1 | m | M K80 |
| Dark lenses in the gneiss | several cm to a few tens of m long | m | M K80 |
| Schist outcrops in brush and rubble | 0.5 to 10 wide | m | M K80 |
| Amphibolite into gneiss | sharp, in places interfingered over 4 to 6 | m | M K80 |
| Pebbles in the conglomerate | 0.015 to 0.15, stretched | m | M K80 |
| Joints | common, several directions in one outcrop, no regional pattern; very strong along the granite contact | - | M K80 |
| Joint spacing, opening | not found; 0.15 / 0.5 / 1.5 used | m | E |
| Gneiss colour | "grey to tan", dark mica in an off-white ground; limonite gives "a tan to medium brown cast", chlorite a green one | words | M K80 |
| Amphibolite colour | dark brown weathered, black to dark green fresh, brown soil above it | words | M K80 |
| Schist colour | black, grey, green, tan, silver by the main mica | words | M K80 |
| Migmatite from a distance | medium brown, against the pale granite and quartzite | words | M K80 |
| Schist share of the whole | 0.25 | - | E (order of abundance only) |
| Talus, block size, roughness, lichen | not found | - | E in the row |

## 3. Alta stock, marble, hornfels

| Quantity | Value | Unit | Status, source |
|---|---|---|---|
| Rock | granodiorite, "pale to medium gray", grains 2 to 3 mm, light minerals four times the dark ones | - | M PP201 |
| Joint sets | N 35 E dipping 80 NW; N 85 E dipping 80 NW | deg | M B1977 (250 stations). The scan reads "goo"; 80 is my reading |
| Joint spacing | about 0.02 to more than 1; one or two good sets per outcrop | m | M B1977 |
| Joint trace | several to tens | m | M B1977 |
| Fractures per metre | under 1 to over 20 | 1/m | M B1977 |
| Joint faces | nearly plane; pyrite and chlorite film "at nearly every outcrop" | - | M B1977 |
| Against Little Cottonwood granite | darker, more hornblende, no large feldspars | - | M PP201 |
| Marble | limestone and dolomite whitened and coarsened; "broad banding in blue-gray and white" mostly along the bedding; "altogether white" close to contacts; dolomite like loaf sugar | - | M PP201 |
| Reach of the baking | 1.25 at most | km | M S20 |
| Bleached share against distance | 1 at the contact to 0 at 1.25 km | - | end points M, curve E |
| Hornfels (lower Ophir) | "tough, dark, chocolate-brown", breaks into regular joint blocks; calcareous beds banded chocolate and green; keeps its rusty stain | - | M PP201 |
| Rust | from pyrite in joints and ore fissures; fissures at Alta strike N 60 to 70 E, dip 60 to 65 N | - | M PP201, B1977. Area share E |

## 4. Dikes

Traced on MAP: 88 dikes, 33.1 km (66 `ind`, 13 `sd`, 7 `ld`, 2 `pd`). A dike under talus is not on the map, so lengths are lower bounds.

| Quantity | Value | Status |
|---|---|---|
| Dikes per 1024 m cell, wall rock around Alta | 21 12 7 6 4 4 3 3 3 3 3 2 1 1 1 1 1 1 1 1 in 20 cells; bedrock area is 29 cells: mean 2.7 | M MAP, zeros D |
| The same, Little Cottonwood granite | 3 2 1 1 1 1; window 12.4 cells: mean 0.73 | M MAP |
| Length, intermediate | p10 / median / p90 / max 100 / 189 / 669 / 1917 m | M MAP |
| Length, silicic | 145 / 457 / 1247 / 1333 m on the map; the Grizzly dike runs at least 8 km in pieces (PP201: 5 miles) | M |
| Length, lamprophyre | 250 / 477 / 1191 / 1709 m | M MAP (n 7) |
| Strike, intermediate | mean N 54 E, circular spread 20 deg | M MAP |
| Strike, silicic | mean N 58 E, spread 27 deg | M MAP |
| Strike, lamprophyre | N 40 to 56 E in the wall rock; N 4 to 60 W in the granite | M MAP (3 and 4) |
| Check from another source | "three major trends: N 5 W to N 10 E, N 40 to 60 E, N 80 E to E-W", "steep dips" | M B1977 |
| Bends along the trace | rms 9 deg (intermediate), 15 deg (others) | M MAP |
| Dip | "nearly vertical", "steeply southward"; 75 to 90 used | words M, numbers E |
| Width, intermediate | 3.0 to 3.7; 3.7; the big altered diorite dike 55 | M PP201 |
| Width, silicic (alaskite) | 7.6; drawn to scale in the granite 22 to 35 | M PP201, MAP |
| Width, "decomposed basic dike" at the Logger mine | 1.8 to 6.1, strike N 30 E | M PP201 |
| Width distribution between those | tables in the code | E |
| Intermediate: colour | medium grey, dark grey to light grey-green where altered; feldspar 5 mm, hornblende to 10 mm | M PP201 |
| Silicic: colour | "creamy or yellowish white", "stained in places with orange or red ocher" | M PP201 |
| Silicic: how it breaks | conchoidal, not in joint blocks; platy parallel to the walls beside them | M PP201 |
| Lamprophyre: colour | dark grey with a greenish cast, fine-grained; pitted where hornblende weathers out; mica 1 to 2 mm | M PP201 |
| Relief | one dike fissure "deeply incises the quartzite cliff" west of Pittsburg Lake; the Grizzly dike is "prominently exposed" | M PP201, depth E |

**So most dikes are not dark.** 75 % are grey porphyry about as bright as the granodiorite, 15 % are nearly white, 8 % are the dark ones.
Against white marble or pale quartzite the grey ones still read dark (0.21 against 0.35 to 0.75).

## 5. Colours (linear Rec.709)

| Entry | Value | From |
|---|---|---|
| quartz-feldspar gneiss | 0.309 0.269 0.229 | M ECO, mean of 5 (gneiss2, 3, 8, ward79, ward82) |
| amphibolite | 0.076 0.077 0.070 | M ECO, mean of 3 hornblende schists and gneisses (schist2, ward86, gneiss6) |
| mica schist | 0.158 0.141 0.116 | M ECO, mean of 2 (schist3, ward83) |
| granodiorite | 0.220 0.214 0.188 | M ECO, mean of 4 (granodior_h1, tonalite_h1, ward24, ward26) |
| diorite (Clayton Peak) | 0.106 0.116 0.108 | M ECO, one sample |
| white marble; dolomite marble | 0.753 0.744 0.690; 0.510 0.468 0.396 | M ECO, one sample each |
| hornfels | 0.110 0.110 0.103 | M ECO, mean of 3 |
| intermediate dike | 0.220 0.205 0.173 | M ECO, mean of 4 porphyries (ward25, 27, 30, 32) |
| silicic dike | 0.541 0.494 0.392 | M ECO, mean of an aplite and 3 white rhyolites |
| lamprophyre dike | 0.085 0.084 0.081 | M ECO, one sample (Spanish Peaks) |

None of these samples is from the Wasatch. Weathered and stained versions in the code are E, tinted as the words above say.

## 6. What the engine draws today (read, not rendered)

1. **`metamorphic` (7) and `volcanic` (6) have no rock at all.** `index.json` of field v20 has end members only for quartzite, carbonate and
   granitic. `rock_unmix` returns `valid = false` where the end member is missing (`rock_unmix.slang`, `ar.w < 0.5`), so the resolve shows
   the plain ground there. In Little Willow that hides 1,685 cells, 226 of them with a rock share over 0.1. Class 4 has the same gap.
2. If an end member were added alone, `rf_palette` has no case for 6 or 7: they would get the pink, iron-stained quartzite with Olympus bedding.
3. The Alta stock, Clayton Peak diorite and Little Cottonwood granite are one granite. No dike and no whitening exist.

First look at 500 m: brown broken crags with a dark belt at the canyon mouth, a white and blue-grey banded wall at Alta, thin straight
stripes climbing to the north-east. At 5 m: wavy light and dark layers a hand wide; salt-and-pepper grain with rusty joint faces.

## Tests

Ten tests, plain `rustc` on pod 3, 1,000 seeds: dike count, lengths, strikes, widths, bends, cover near against far (within 1 %), layer and
belt shares, attitude. Nine wrong values were put in on purpose: six were caught at once, three only after the tests were made tighter.
Not built into the app, not rendered.

## Wiring (for `col-rocks`)

- `lib.rs` end members when `index.json` has none: class 7 = `LITTLE_WILLOW.mean_rgb()`, class 6 = `dike_rgb(Kind::Intermediate)`.
- Formation rows: `LITTLE_WILLOW` for `little-willow`, `ALTA` for `alta`, `CLAYTON_PEAK` for `clayton-peak`; `MARBLE` and `HORNFELS` have no
  code yet: they need the distance to the `alta` cells, then `bleach(distance)`.
- Dikes: `district(seed)` returns every dike once. Put it in one storage buffer with a coarse grid index; `Dike::hit` is the per-pixel test.
  `mean_cover(host)` is the far value. Frame: metres east, north, up from the rock anchor (40.6566, -111.7712), 1/256 m integers.
- Draw these dikes only on bedrock, and not on `alta` or `clayton-peak` cells: they were counted in the wall rock. Inside the Alta stock
  B1977 reports vertical aplite and pegmatite dikes; I have no count for them, so they are not built.
- Foliation: `foliation(p)` gives the height across the layers, `layer_at` the layer, `belt_at` the gneiss, schist or amphibolite.
