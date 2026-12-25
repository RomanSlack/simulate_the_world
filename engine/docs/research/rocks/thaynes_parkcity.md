# Park City Formation, Woodside Shale and Thaynes Formation

Agent `rock-thaynes-parkcity`, 2026-12-25. Form in code: `layers/geology/src/forms/thaynes_parkcity.rs`.
**M** measured (a source gives it), **D** derived (sum shown), **E** estimate (judgement).
Feet are the source's; 1 ft = 0.3048 m. Order from below: Weber Sandstone, Park City (Permian), Woodside, Thaynes (Lower Triassic), Ankareh.
`rock-limestones` does not hold these three. Border with `rock-nugget-ankareh`: the red "mid-red" shale inside the Thaynes is here, everything above the last Thaynes limestone is theirs.

## Where they are

- **Grandeur Peak and the north side of lower Mill Creek Canyon**: Park City and Woodside at the bottom, Thaynes from there to the summit and over the ridge (M, map [1]; summit also [7]).
- **Reynolds Flat, Big Cottonwood**: Park City (M [7]); a conspicuous Thaynes cliff to the north of it, against older limestone at the Silver Fork fault (M [3]).
- **Scott Hill and the head of Big Cottonwood**: a belt of all three, partly baked and pale (M [3]). **Park City**: Woodside is the country rock of the hills by the town (M [3]).
- **Red Butte, Dry and Emigration canyons** (M [2]).

## Table

| Quantity | Park City | Woodside | Thaynes |
|---|---|---|---|
| Thickness, Red Butte to Dry Canyon | 974 ft (297 m), M [2] | 384 ft (117 m), M [2] | 1,931.5 ft (589 m), M [2] |
| Thickness, Grandeur Peak and Mill Creek | 700 to 900 ft (210 to 280 m), much deformed, M [1] | 400 to 1,000 ft (120 to 300 m), M [1] | 1,800 to 2,400 ft (550 to 730 m), M [1] |
| Thickness, Big Cottonwood | 575 ft (175 m), M [3] | 1,090 ft (332 m), M [3] | 1,180 ft (360 m), M [3]; the parts in [4] add to 1,190, its text says 1,290 |
| Thickness in the form | 974 ft | 700 ft (D, middle of [1]) | 1,946 ft (D: Granger's beds as printed add to 14.5 ft more than his total) |
| Rock | sandy limestone and dolomite, limy sandstone, dark grey phosphatic shale in the middle; nodular and bedded chert, M [1] | shale, siltstone, fine sandstone, M [1]; under 6 to 9 ft of greenish shale at the base, M [1] | limestone, very fine sandstone and siltstone, some olive and light red shale, M [1] |
| Shale share | 28% (D: 272 of 974 ft [2]) | over 90% (D from "without material exception" [4]) | 35% in beds named shale (D: 676 of 1,946 ft [2]); 38% in the form |
| Pure bluish-white limestone | - | a few feet, M [2] | 15% (D: 289 of 1,946 ft [2]), more as lenses |
| Red shale inside | "very little", M [3] | - | "mid-red" 114 ft (D: 20 + 30 + 64) about 500 ft over the base in Big Cottonwood, M [3]; three reddish-brown units of 18, 46 and part of 125 ft at Red Butte, M [2] |
| Bed thickness | thin to massive; one very resistant bed of 75 ft, M [2]; Grandeur member mostly thick to massive, M [5] | thin laminae; layers up to several inches, M [4], [6] | medium to thick; the marker limestone thick to very thick, M [1] |
| Bed thickness in the form, p10 / median / p90 by height (D, targets E) | 0.10 / 0.33 / 0.93 m | 0.031 / 0.047 / 0.070 m | 0.047 / 0.33 / 0.68 m |
| Mean bed attitude near Grandeur Peak (D from [1], see below) | 53 toward 352, n 30, R 0.56 | 48 toward 328, n 8, R 0.71 | 65 toward 340, n 18, R 0.87 |
| Habit | slope to ledge, weaker than the Weber below, M [1], [3] | "slope former with very few outcrops", M [1]; even slope "densely overgrown with grasses, shrubs, and aspen", M [4] | ledge to cliff, M [1]; sandstone and limestone "stand out as reefs" in the upper part, M [3]; "brushy and ledgy", M [4] |
| Share of the ground that is bare rock | 15%, E | 3%, E | 30%, E |
| Chert | 9% of the Grandeur member (D from [5]: 25 of 278 ft); 20 to 40% in the richest units; nodules up to 0.8 ft thick, layers 0.2 ft on average, M [5]; one bed of 52 ft of grey and white banded chert, M [3] | none | light brown-grey, thin and discontinuous, M [1]; not in the form |
| Chert in the form | 6% (nodules 0.04 to 0.16 m thick, plus one unit with 16% bedded chert) | 0 | 0 |
| Phosphate rock | beds of 0.3 to 1.1 ft in the Grandeur, M [5]; in three shale members, M [2]; 8 to 16% of those members is E | - | - |
| Block after a fall | 2.5 x bed spacing long; see limestones.md (ratios M in California [8]) | flaky chips, M [3]; size E | some "breaks in slabs", M [3]; size as Park City |
| Joint spacing | equal to bed thickness (limestones.md, general survey), not measured here | same | same; "vertical sheeting" in one sandstone, M [3] |

### Colour

| Rock | Words of the source | Linear Rec.709 in the form | Basis |
|---|---|---|---|
| Thaynes pure limestone | "bluish-white" [2], light blue-grey [3], light grey [1] | 0.353 / 0.364 / 0.353 | luminance 0.36, E: between Munsell N6 (0.30) and N7 (0.43), inside the measured limestones (up to 0.39) |
| Thaynes limy sandstone | grey-blue fresh, "deeply stained with a brown pigment", largely manganese oxide [3]; "becomes a ... brown sandstone" [4] | 0.177 / 0.145 / 0.118 | hue of `rock_shale_brown`, luminance 0.15 E |
| Thaynes sandy limestone | "yellowish-buff", "yellowish-tan" [2] | 0.355 / 0.291 / 0.235 | same hue, 0.30 E |
| Olive shale | "olive-green", "greenish-brown" [2], [3] | 0.150 / 0.146 / 0.100 | as in limestones.rs, E |
| Red shale | "grayish-red, reddish-brown, and red" [1], "dark-purplish red" [3] | 0.181 / 0.117 / 0.106 | hue of `rock_argillite_red` (one sample), luminance 0.13 E (Munsell value 4 is 0.12) |
| Black shale | dark grey [1], [2] | 0.103 / 0.105 / 0.103 | `rock_argillite_grey`, measured |
| Phosphate rock | very dark, with a "characteristic pale blue-gray bloom on the weathered surface" [3] | 0.186 / 0.200 / 0.215 | E |
| Chert | medium bluish grey to dark grey [2] | 0.140 / 0.129 / 0.113 | luminance 0.13 E |
| Park City limestone | weathers light bluish grey to yellowish grey [2], pale grey [9] | 0.324 / 0.297 / 0.262 | hue of `rock_limestone_grey`, 0.30 E |

Column means (D), bare weathered rock, then with stain, varnish, lichen (`mean_rgb`, shares E):
Park City 0.274 / 0.249 / 0.220, then 0.259 / 0.233 / 0.202. Woodside 0.188 / 0.124 / 0.111, then 0.184 / 0.122 / 0.109. Thaynes 0.257 / 0.229 / 0.197, then 0.235 / 0.208 / 0.177.

**The sources disagree about the Woodside.** Granger [2] measured pale brown shale at Dry Canyon, without red. The later map [1] doubts that it was the Woodside at all. Everywhere else it is red. The form is red.

### Bed attitudes from the map service

The Utah Geological Survey serves map 285DM as data [1]. All bedding symbols (dip, dip azimuth, overturned or not) were joined to the unit polygon they lie in. Means are the vector mean of the poles, overturned beds flipped; R is 1 when all are alike.
The south side of Mill Creek and everything older leans one way (Tintic 46 toward 341 with R 0.99, Mutual 43 toward 346, Deseret 54 toward 330, Weber 56 toward 337). North of it the beds are **folded**: all 55 Thaynes symbols give R 0.57, with dips from 8 to 90. Only the south flank of Grandeur Peak is steady (latitude 40.700 to 40.710: 70 toward 342 for 13 symbols, 52 toward 336 for 5, taken together as 65 toward 340). One plane per formation is right for the older rocks and wrong for these.

## What the engine draws today (read from `swarm/col-rocks`, not rendered)

- **Thaynes** has a code (class 3, form 5) with no measured row. It is drawn as the plain carbonate: one colour, darkened by its satellite tone (seen 0.076 / 0.081 / 0.043, greener and darker than any other limestone, because brush covers it), with the blocks, joints and bed plane of the quartzite. **Biggest visible error: no bands.** A visitor on the Grandeur Peak trail sees pale blue-grey ribs, a factor of 2.4 brighter than the brown ledges between them, with grassy grooves where the shales are.
- **Park City** has a code (class 3, form 4), but no entry in `formation_table.rs`, since too few cells are over half rock. It is drawn as plain carbonate, without chert or black shale.
- **Woodside** shares the code "red-beds" (class 4, form 3) with the Ankareh. Class 4 has no rock colour, so it draws no rock. For the Woodside that is nearly right: it hardly crops out. What is missing is **red soil and chips** under the plants of its slope.

## The form

`bed_at(column, z, seed)` gives member, rock, base, thickness, recess and tone. A member is a mix of up to three rocks and each bed is one of them, picked by its hash. `face_rgb` adds chert nodules. `member_rgb` and `column_rgb` are the exact means for far views. The Park City and Thaynes columns are Granger's sections, member by member, base first. Mix shares inside a member ("interbedded", "some white lenses"), recess depths and the tone spread of 18% are E.
`OUTCROP` is the share of ground that shows rock (E).

Tests (8, plain `rustc`, pod 7): thickness, tiling, same bed from any height, bed percentiles over 1,000 seeds within 12% of the rows, rock shares against the measured feet, chert size and share, bands and redness, near mean against far mean within 3% for every member. The bed percentile test failed on my first guesses for the Woodside (0.08 against 0.070 m) and the Thaynes (0.85 against 0.68 m), and the rows were then set from the column, so that test holds rows and column together, not against nature.

## Wiring

For `col-rocks`. In `forms/thaynes_parkcity.rs` replace lines 1 and 2 by `use crate::formation::*;`, then:

```rust
pub mod thaynes_parkcity;                                   // forms/mod.rs
// formation_table.rs, last field of the entry (3, 5, "Thaynes Formation", ...):
Some(&thaynes_parkcity::FORMATIONS[2])
```

1. `FORMATIONS` is [Park City, Woodside, Thaynes], `COLUMNS` in the same order.
2. Thaynes and Park City palette for `rock.slang`: pale 0.353 / 0.364 / 0.353, body 0.355 / 0.291 / 0.235, iron 0.177 / 0.145 / 0.118.
3. The table's satellite tone darkens the Thaynes for its brush. If the rock's own colour comes from this row, set its tone to 1, or the plants are counted twice.
4. Split "red-beds" in `build_formation.py`: map symbol `TRw` to Woodside, `TRa` to Ankareh. Codes 4 | 4 << 4 and up are free.
5. Woodside ground: tint soil and litter toward its `mean_rgb` instead of drawing rock.
6. Shader port of the split loop without `break` (it hangs the L40S), as for the limestones.

## Not found

Joint counts, talus angles, block sizes, lichen cover and a measured spectrum of any of these rocks from the Wasatch; bed thickness counts (only words); a photo comparison was not made.

## Sources (all opened)

1. McKean, *Geologic map of the Sugar House quadrangle*, Utah Geological Survey Map 285DM, read as data (unit descriptions, bedding symbols): https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer (symbols in layer 3176, units in 3177). The PDF did not download.
2. Granger 1953, *Stratigraphy of the Wasatch Range near Salt Lake City*, USGS Circular 296. https://pubs.usgs.gov/circ/1953/0296/report.pdf
3. Calkins and Butler 1943, USGS Professional Paper 201, pages 30 to 32. https://pubs.usgs.gov/pp/0201/report.pdf
4. Boutwell 1912, *Geology and ore deposits of the Park City district*, USGS Professional Paper 77, sections on the Woodside and Thaynes. https://pubs.usgs.gov/pp/0077/report.pdf
5. McKelvey and others 1959, USGS Professional Paper 313-A, table 1 (Grandeur member, mouth of Mill Creek Canyon, pages 12 and 13). https://pubs.usgs.gov/pp/0313a/report.pdf
6. Utah Geological Survey Public Information 87 (Mill Creek road guide), text extracted by `rock-nugget-ankareh`. https://ugspub.nr.utah.gov/publications/public_information/pi-87.pdf
7. Bryant 1990 (1:100,000), read point by point through https://macrostrat.org/api/v2/geologic_units/map
8. Verdian and others 2021, taken from [limestones.md](limestones.md) (branch `swarm/rock-limestones`), **not opened by me**.
9. USGS Open-File Report 85-638, plate 1. https://pubs.usgs.gov/of/1985/0638/plate-1.pdf
