# Limestones of the central Wasatch: Deseret, Gardison, Maxfield

Agent `rock-limestones`, 2026-12-25. Form in code: `layers/geology/src/forms/limestones.rs`.
**M** measured (a source gives it), **D** derived (sum shown), **E** estimate (judgement).
Feet are the source's; 1 ft = 0.3048 m. The Gardison is the "Madison limestone" of reports before 1961.

## Where they are

- **Not on Grandeur Peak or Mount Aire.** At those two summits (coordinates from memory) Bryant's 1:100,000 map gives Thaynes Limestone and Nugget Sandstone [7]. The quadrangle map also has Triassic to Permian rocks around Grandeur Peak [2].
- **Neffs Canyon** (M, map read [2]): Gardison and Deseret on both sides of the creek. Maxfield is a sliver of 0 to 20 m on the south side, cut out by an unconformity.
- **Upper Big Cottonwood** (M [1], [7]): Reed and Benson Ridge, Days Fork, Silver Fork, Honeycomb, Solitude, Devils Castle, and the canyon sides near the Maxfield mine. The largest outcrop by far.
- **Mill Creek**: the road guide shows Mississippian rocks only on the south ridge skyline [3].
- **Map symbols**: Md, Mg, Cm (Sugar House quadrangle [2]); undivided on the Cottonwood map [1].
- **State map (SGMC, 1:500,000)**: it does separate them, as "Great Blue Ls, Humbug Formation, and Deseret Limestone", "Gardison and Lodgepole Limestones" and "Bloomington Formation, Maxfield Limestone, and Ophir Formations" [7]. By `ROCKTYPE` in `build_rock.py` the first two become `carbonate` (read, not run); the third is part shale and was not checked. Its lines are coarse: it puts one Kessler Peak point in Deseret where the 1:100,000 map has Maxfield, and part of the canyon floor in glacial deposits.

## Table

| Quantity | Deseret | Gardison | Maxfield |
|---|---|---|---|
| Age | Mississippian | Lower Mississippian | Middle Cambrian |
| Thickness | 900 to 950 ft (274 to 290 m) in the Cottonwoods, M [1]; 150 to 275 m at Neffs, M [2] | 450 ft (137 m), M [1]; 100 to 180 m, M [2] | about 600 ft (183 m), varies, M [1]; 0 to 20 m at Neffs, M [2]; 1,039 ft in City Creek, M [4] |
| Bed thickness | medium to very thick, M [2]; crinoidal stratum thick, M [1] | mostly under 1 ft, M [1]; 6 in to 3 ft in one unit at the type section, M [5] | flags of 1 to 2 in; elsewhere thin to thick, M [1] |
| Bed thickness in the form, p10 / median / p90 by height (D from members, targets E) | 0.29 / 0.51 / 0.89 m | 0.18 / 0.30 / 0.49 m | 0.06 / 0.51 / 0.97 m |
| Dip near Mount Olympus (Neffs, symbols read off the map [2]) | about 45 to 65, taken as 52 toward 338 (M; azimuth by eye, +-15) | 36 to 50, taken as 44 toward 330 | 33 to 40 in the beds around it, taken as 36 toward 330 |
| Dip in upper Big Cottonwood | not found | not found | not found |
| Habit | cherty part resistant, crinoidal stratum makes the most rugged crest, top 200 ft poorly exposed, basal shale a saddle, M [1], [2] | cliff, "distinguished by thin bedding", M [6] | "moderately resistant", ledges; shale and one 2 ft bed weather to grooves, M [1] |
| Chert | "very cherty" in about 500 ft, nodules several inches wide that merge into pods, M [1]; at Tintic 1 to 3 in thick, a few inches to several feet long, 20 to 30% of the rock where rich, M [5] | "here and there", mostly in the upper part, M [1]; at Tintic layers of 1 to 5 in every 8 to 12 in, M [5] | none of this kind; thin sandy laminae stand in relief, M [1] |
| Chert share in the form | 15% in the two cherty members, 1% in the top, D | 4% in the upper member, D | 0 |
| Chert colour | near the limestone's when fresh, surface dull and brownish, M [1] | same | - |
| Mottling | few beds near the top, M [1] | some yellowish grey, M [4] | light on dark grey "clouds", white "worms", buff clay mottles with shale, M [1] |
| Mottle share | 0 (E) | 0 (E) | 9 to 26% by member (E) |
| Fresh colour | medium dark grey, M [4] | very dark to nearly black at the base, blue-grey, M [1] | medium grey to almost black; white band, M [1] |
| Weathered colour | medium grey, one unit light grey, M [4]; crinoidal bed very pale smoky grey, top light blue-grey, M [1] | medium bluish grey, M [4] | light bluish grey with pale yellowish brown mottles, M [4]; white band yellow to bluish white, M [1] |
| Weathered face, linear Rec.709, column mean with chert and mottles (D) | 0.248 / 0.247 / 0.234 | 0.185 / 0.190 / 0.184 | 0.221 / 0.209 / 0.187 |
| Same with stain, streaks and lichen, `Formation::mean_rgb` (D, shares E) | 0.234 / 0.227 / 0.209 | 0.184 / 0.182 / 0.170 | 0.213 / 0.198 / 0.172 |

For all three:

| Quantity | Value | Status and source |
|---|---|---|
| Joint spacing over bed thickness | most published layers 0.76 to 1.25; 1 used | M for layered rocks in general [8]; not found for these units |
| Joint attitude | nearly vertical north to south joints; ore fissures N 60 to 75 E dipping 60 to 70 N | M, upper Big Cottonwood and Alta [1] |
| Joint sets in the form | at right angles to the beds, down the dip (68/90) and along strike (158/38), the second 1.5 times wider | D from the bed dip; 1.5 is E |
| Joint opening | 1 / 5 / 30 mm | E |
| Fallen block | middle axis 1.42, long 2.5, short 0.69 (median) times the joint spacing (0.48 was a misreading, corrected by vt-rock-quartzite) | M in California, no limestone among the rock types I saw listed [9]; block sizes D |
| Roundness of blocks | 0.15 | E |
| Talus angle, talus cover | not found | - |
| Solution rills (rillenkarren) | mean width 1.3 to 2.1 cm worldwide; depth 5.6 mm at 1.9 cm wide (D: W = sqrt(4D / 0.065), Canadian Rockies fit) | M [10]; whether they are common here: not found |
| Solution pits (rainpits) | 20.9 mm wide (SD 7.6), 9.3 mm deep (SD 5.0) on reef limestone; on slopes under 20 deg, typical of semi-arid ground | M, Queensland [10] |
| Dark water streaks | films of blue-green algae along seepage lines ("Tintenstriche") | M that they exist on limestone scarps [10]; 4% of a face is E |
| White lime streaks | not found in a source; 0 in the form | - |
| Lichen | 8 rock lichens on a limestone summit against at least 38 on a quartzite one, Great Basin | M [11], species not cover; 8% dark crust and 1% yellow-green are E |
| Caves | Neffs Cave: 354 m deep, 520 m long, along a fault in limestone and shale; formation not named | M [12] |
| Roughness over 1 m (RMS) | 4 to 30 mm, by row | E |

### Colour, how it was derived

Brightness is the Munsell value of the rock colour chart that report [4] states it used: medium dark grey N4 0.120, medium grey N5 0.198, medium light grey N6 0.30, light grey N7 0.431 (values from memory, chart not opened). Hue is the mean of ten measured limestones, `rock_limestone_grey` in [measured-optics.md](../measured-optics.md) (0.268 / 0.246 / 0.217), for "grey". For "blue-grey" it is neutral (E): the measured stones are slightly warm and the chart colour slightly blue. The ten stones span luminance 0.10 to 0.39, so all values here lie inside the measured range.

## What the engine draws today (read, not rendered)

- `carbonate` **does** get a material. By default (`STW_QZ_WEATHERED` 2) `rock.slang` runs `rock_face` on every rock class. The two older materials were quartzite only.
- It has its own palette (`rf_palette`, `lith == 3`), but **the blocks, joints and bed attitude of the quartzite** (dip 52.7 toward 340.1). In Neffs Canyon that attitude is right within the reading error. There is no bed sequence, no chert, no mottling, and no soft beds.
- **Biggest error, colour.** The shader's palette is only a ratio around its own mean, so the far colour is the end member in `index.json`: 0.1505 / 0.1365 / 0.0854, blue over red **0.57**. Ten measured limestones give **0.81**. The value is the raw median of 166 satellite cells. `build_rock.py` replaces that tan mixture by laboratory hue for quartzite (`LAB_CHROMA`) but has no entry for carbonate, so limestone is drawn olive-brown.
- Rock is shown only where slope plus convexity passes about 42 to 52 degrees. A ledge-and-slope hillside of limestone is therefore mostly soil and plants.

At 500 m a person sees parallel ledges, pale and dark bands (the white Maxfield bed, the crinoidal stratum) and grooves between them. At 5 m: brown chert knots standing out of grey rock in rows, and buff mottles. The engine draws none of these.

## The form

`bed_at(column, z, seed)`: height along the bed normal to member, bed, soft or hard, recess and tone. Members have the measured thicknesses in measured order, base first. Beds come from a hashed integer split, so they tile the column exactly. `face_rgb` adds chert and mottles, `member_rgb` and `column_rgb` are the exact means for views that no longer resolve them. Recess depths, the share of soft beds (0 to 30%, shales all) and tone spread (18%) are E.

- Deseret, base first (ft): shale 25, cherty 225 (D: 900 less the rest), crinoidal 100, cherty 250, light 300. Generalized section of [1]; page 25 has the crinoidal bed at 10 to 110 ft.
- Gardison: dark fossil beds 50, blue-grey 270, upper with some chert 130. The total and the 50 are M; where the chert begins is E.
- Maxfield: 165 ft east of the Pittsburg mine and 280 west of the Sampson shaft (the source's total says 270, its beds add to 280), plus the upper member at its greatest thickness, 100.
- The Fitchville Formation (150 to 200 ft, pale dolomite [2]) lies between Maxfield and Gardison and is not in the form.

Tests (7, plain `rustc`, pod 3): thickness, tiling, same bed from any height in it, bed percentiles over 1,000 seeds within 10% of the rows, Gardison beds mostly under a foot, chert size and share, and near mean against far mean within 3% for every member and column. The percentile and colour tests both failed on my first guesses for the rows (0.24 against 0.30 m, and 5% in blue). The rows were then set from the column, so these two tests hold rows and column together; they do not check either against nature.

## Wiring

For `col-rocks`. In `forms/limestones.rs` replace line 1 by the crate's own `formation` module, then:

```rust
#[path = "forms/limestones.rs"]
pub mod limestones;            // lib.rs
limestones::FORMATIONS         // [Deseret, Gardison, Maxfield], class 3
limestones::COLUMNS            // same order, for bed_at, face_rgb, column_rgb
```

1. Colour first, no new geometry: in `build_rock.py`, `LAB_CHROMA["carbonate"] = [0.268, 0.246, 0.217]`. Without rebuilding the field, scale the loaded end member to that hue at its own luminance (0.136): 0.1465 / 0.1346 / 0.1186.
2. `rf_palette(3)`: pale 0.465 / 0.427 / 0.376 (crinoidal, light grey), body 0.194 / 0.200 / 0.194, iron 0.355 / 0.291 / 0.235 (buff).
3. Beds: `z` is `cam_j.z` plus the pixel's offset, already in 2^-8 m along the bed normal. The anchor is on Mount Olympus, so the height within a formation is arbitrary; one constant offset per formation sets it.
4. With only one `carbonate` class, use Deseret: it is the thickest and most exposed.
5. A shader port needs the split loop written without `break` (it hangs the L40S). Depth is about 5 on average (D: cells of 16 to 32 targets).

## Sources (all opened)

1. Calkins and Butler 1943, *Geology and ore deposits of the Cottonwood-American Fork area*, USGS Professional Paper 201, pages 14 to 26. https://pubs.usgs.gov/pp/0201/report.pdf
2. McKean, *Geologic map of the Sugar House quadrangle*, Utah Geological Survey Map 285DM. https://ugspub.nr.utah.gov/publications/maps/m-285/m-285.pdf
3. Utah Geological Survey Public Information 87. https://ugspub.nr.utah.gov/publications/public_information/pi-87.pdf
4. Granger 1953, *Stratigraphy of the Wasatch Range near Salt Lake City*, USGS Circular 296. https://pubs.usgs.gov/circ/1953/0296/report.pdf
5. Morris and Lovering 1961, *Stratigraphy of the East Tintic Mountains*, USGS Professional Paper 361, pages 89 to 97 (type section of the Gardison, about 90 km south). https://pubs.usgs.gov/pp/0361/report.pdf
6. Orem quadrangle, USGS GQ-241. https://pubs.usgs.gov/gq/0241/report.pdf
7. Bryant 1990 (1:100,000) and the State Geologic Map Compilation (Horton and others 2017), read point by point through https://macrostrat.org/api/v2/geologic_units/map
8. Thesis chapter reproducing the literature survey of Bai and Pollard 2000 (its figure 5). https://upcommons.upc.edu/server/api/core/bitstreams/81609cf0-bf91-49fd-a038-f44522ef45a9/content ; Ruf and others 1998 give 0.8 to 1.5 for the inverse. https://personal.ems.psu.edu/~jte2/references/link120.pdf
9. Verdian and others 2021, Earth Surface Dynamics 9, 1073. https://esurf.copernicus.org/articles/9/1073/2021/ (read through a page summary)
10. Gines and others (editors) 2009, *Karst Rock Features: Karren Sculpturing*, pages 39, 170 to 177, 185 to 210. https://omp.zrc-sazu.si/zalozba/catalog/download/742/3126/235?inline=1
11. US National Park Service, *Lichen diversity in Great Basin National Park*. https://www.nps.gov/articles/000/lichen-diversity-in-great-basin-national-park.htm (page summary)
12. https://en.wikipedia.org/wiki/Neffs_Cave (page summary)

Not opened: the Mount Aire quadrangle map (USGS GQ-379; only its cover sheet is in the file) and Granger and others 1952, whose Cottonwood thicknesses [2] quotes.
