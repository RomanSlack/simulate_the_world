# Little Cottonwood stock (granite, quartz monzonite)

Form: `layers/geology/src/forms/granite.rs`. Survey: `layers/geology/tools/granite_joint_survey.py`. 2026-12-25, rock-granite.

**measured** = the source (or our lidar run) gives it. **derived** = computed from measured values, sum shown. **estimate** = judgement. Colours are linear Rec.709.

## Where and what

| | value | kind | source |
|---|---|---|---|
| map unit | Tlc, Little Cottonwood stock, Oligocene. Granite to quartz monzonite to granodiorite, equigranular to coarsely porphyritic | measured | [1] |
| state map | class 5 `granitic` finds it. SGMC lumps it with the Alta, Clayton Peak and Pine Creek stocks (seen through Macrostrat, six points) | measured | [2] |
| exposed | both walls of Little Cottonwood Canyon from about 111.775 W eastwards, Bells Canyon, Lone Peak | measured | [1], place-granite's probes |
| contact | dark Big Cottonwood Formation against pale granite on the north wall at the canyon mouth | measured | [3], photo |

## Grain and colour

| quantity | value | kind | source |
|---|---|---|---|
| feldspar megacrysts, length | 2 to 6 cm across (map); 2 to 10 cm, common throughout, rare in the most felsic unit; up to 6 cm | measured | [1]; [4]; [5] |
| their share, number on a face | 2.5% of volume, about 40 per m2 | estimate | |
| groundmass grain | 4 mm. Known only: over 1 mm (it shrinks to 1 mm within 10 cm of the contact) | estimate | [5] for the bound |
| minerals, in order of phenocrysts | plagioclase, quartz, K-feldspar, biotite, hornblende; magnetite, sphene, apatite, zircon | measured | [1] |
| quartz / plagioclase / K-feldspar / biotite / hornblende / rest | 26 / 41 / 22 / 9 / 1 / 1% | estimate | no modal table found; SiO2 65 to 73% [6] |
| colour in words | medium light gray to medium gray (Munsell N6 to N5: luminance 0.30 to 0.20) | measured, luminance derived | [1] |
| fresh rock | 0.236 / 0.225 / 0.202 (luminance 0.226, inside N5 to N6) | measured on ten similar rocks, none from this stock | `measured-optics.md`, `rock_granite` |
| single minerals | in `colour()`: scaled so that the shares above give the fresh rock | derived | |
| weathered face | 0.250 / 0.225 / 0.181, a thin buff film | estimate | |
| iron-stained | 0.300 / 0.215 / 0.140 | estimate | |
| far colour of a natural face | 0.233 / 0.207 / 0.162 with 5% fresh, 6% stained, 2% varnish, 12% dark and 3% green lichen | derived from estimated shares | `FORMATION.mean_rgb()` |

## Dark inclusions

| quantity | value | kind | source |
|---|---|---|---|
| long axis | 29 at Silver Lake: median 9.4 cm, p10 to p90 4.9 to 14.2, largest 32.8 | measured | [5], table 1 |
| long over short | median 1.87, p10 to p90 1.32 to 2.57 | measured | [5], table 1 |
| elsewhere in the stock | 10 cm to 1.5 m | measured | [7]; over 33 cm is not in the form |
| spacing | about one per 4 m2 of face | estimate | "found throughout" [5]; no count found |

## Joints

Lidar: USGS 1 m, 2020, north wall from the Gate Buttress 4.6 km eastward, 0.78 km2 steeper than 50 degrees.

| quantity | value | kind | source |
|---|---|---|---|
| set 1, ribs | dips 56 toward 263 (4.3 times uniform). The 1869 photo shows ribs leaning this way, if it looks north | measured | survey |
| set 2 | dips 77 toward 148 (5.2 times) | measured | survey |
| set 3 | dips 66 toward 21 (3.2 times) | measured | survey |
| on Lone Peak | "east-west and north-south joints are common" | measured | [1] |
| clefts deeper than 0.3 / 0.6 / 1 / 2 m, on a level line | one every 29 / 46 / 86 / 305 m | measured | survey |
| the same, down the slope | one every 47 / 99 / 263 / 2060 m | measured | survey |
| relief at 2-4 / 4-8 / 8-16 / 16-32 m, level line | 0.044 / 0.167 / 0.431 / 0.996 m rms | measured | survey |
| the same, down the slope | 0.017 / 0.070 / 0.245 / 0.607 m rms | measured | survey |
| master joints | every 16 m (set across the slope 24 m), cleft depths solved from the rows above | derived | form |
| joints between them, p10 / median / p90 | 1.3 / 3.2 / 8 m and 2.0 / 4.8 / 12 m; 28% of the ribs have none | estimate | below what 1 m lidar resolves |

The survey cannot see a set that lies along the wall: facets within 25 degrees of the 100 m slope were left out.

## Sheets

| quantity | value | kind | source |
|---|---|---|---|
| attitude | parallel to the rock surface; undulating lenses | measured, New England | [8] p. 32 |
| thickness with depth | 1 ft at the top to 25 ft at 75 ft depth (Crotch Island) | measured | [8] p. 31 |
| used here | thickness = 0.30 m + 0.32 x depth: (7.6 - 0.3) / 22.9 = 0.32 | derived | |
| on steep cliffs | 3 to 6 ft visible at Yosemite; height to thickness about 10 to 1 when it failed | measured | [9] |
| in this stock | not found | | |
| lidar, steep planar rock within 15 / 25 degrees of the 100 m slope | 17 / 44% (chance: 3 / 9%, partly because the slope is made of it) | measured | survey |
| sheets shed | 0 to 6, mean 0.77 m, rms 0.85 m; lidar has 0.66 m down the slope and 1.10 m across (4 to 32 m bands summed) | derived | form |

## Surface, weathering, talus

| quantity | value | kind | source |
|---|---|---|---|
| glacial polish | glassy coat of about 1 to 4 micrometres (Yosemite) | measured | [10] |
| glacier here | maximum 17 to 15 thousand years ago at the canyon mouth | measured | [1] |
| fracture roughness | Hurst exponent 0.75 +- 0.05 (granite in tension) | measured | [11] |
| roughness of a face over 1 m | 2 / 12 / 30 mm rms: polished, common, broken | estimate | |
| weathers to | grus soils | measured | [1] |
| edge rounding, flakes | roundness 0.35; amount not found | estimate | |
| black streaks | moisture-loving lichens on seasonally wet faces (Yosemite) | measured | [12] |
| streak width and spacing, lichen cover here | not found. Leave both to lane moss's `crust.slang` | | |
| boulder volumes | 0.003 to 3000 m3; smaller below more mafic cliffs; the largest at or past the toe (Yosemite) | measured | [13] |
| fallen block, long axis p10 / median / p90 | 0.5 / 1.3 / 4.4 m; b/a 0.82, c/a 0.62; largest 2100 m3 | derived from joints and sheets; the rule that sides stay under 2 to 1 is an estimate | form |

## What the engine draws today, worst first

1. **Tone.** The end member of `granitic` (index.json v21q) is 0.192 / 0.175 / 0.118: darker and yellower than quartzite. `rock_face` returns a ratio, so nothing in the shader corrects it. Read as colour through the band matrix it is 0.198 / 0.163 / 0.105. The measured rock is 0.236 / 0.225 / 0.202.
2. **Frame.** Granite is cut in the bedding frame of the Tintic Quartzite (52.7 toward 340.1). It has no beds.
3. **Talus.** `talus.slang` `rock_mean(5)` is 0.36 / 0.33 / 0.29, brighter than Munsell N6 and 1.9 times the wall it fell from.
4. No sheets, no crystals, no inclusions; the same six block levels as quartzite.

At 500 m a person sees long pale slabs between leaning dark clefts, with stepped sheet edges. At 5 m: salt-and-pepper grain with pale feldspar tablets, and a dark inclusion here and there.

## Wiring, for col-rocks

1. `src/lib.rs`: `mod forms { pub mod granite; }`, and in `granite.rs` replace the first line by nothing and the second by `use crate::formation::*;`. Row: `forms::granite::FORMATION`.
2. End member of class 5: `FORMATION.mean_rgb()`, after the band matrix (it is already a colour), instead of the index.json value.
3. `talus.slang`, `rock_mean(5)`: `float3(0.233, 0.207, 0.162)`.
4. `rock.slang` `block_frame()`, for class 5: rows from `Face::of(100 m slope normal)`: `sets()[0]`, `sets()[1]`, `normal()`, turned from east-north-up to ECEF. They are not at right angles, so orthonormalise or evaluate each set along its own normal. `block()` is the reference for a port; all integers fit 32-bit except the products in `dot` and `cut`.
5. Heights: `block().relief / 256` metres along the slope normal, mean zero, so coarser terrain stays right.
6. Near views (footprint under 8 mm): `fresh(p, seed, fp) / MEAN` multiplies the rock colour. Its cost on a GPU is not measured: up to 81 lattice cells, so fade it out early.

## Tests (pod, plain rustc, 7 pass)

Cleft frequency within 20% of the lidar for six of eight values. **Misses:** clefts over 1 m and 2 m down the slope come every 170 and 609 m, the lidar has 263 and 2060. Sheet law, zero-mean relief, mineral shares and near mean against far mean within 3%, block sizes against the row, same address same block.

## Sources

1. Utah Geological Survey OFR-683DM, Draper quadrangle, unit Tlc: https://ugspub.nr.utah.gov/publications/open_file_reports/ofr-683.pdf
2. https://macrostrat.org/api/v2/geologic_units/map
3. https://geology.utah.gov/map-pub/survey-notes/geosights/g-k-gilbert-geologic-view-park/
4. GSA Rocky Mountain Section 2007, paper 121158: https://studio.m-anage.com/gsa/2007RM/webprogram/Paper121158.html
5. Szymanski, M.S. thesis, Michigan State University: https://d.lib.msu.edu/etd/27853/OBJ/download
6. Michigan State University thesis 26630 (Keetley volcanics and Wasatch stocks): https://d.lib.msu.edu/etd/26630/OBJ/download
7. Webb and others, GSA 2019 poster: https://gsa.confex.com/gsa/2019AM/webprogram/Handout/Paper336920/Poster_Mosher_Final.pdf
8. Dale 1923, USGS Bulletin 738: https://pubs.usgs.gov/bul/0738/report.pdf
9. Wieczorek and Snyder 1999, USGS OFR 99-385: https://pubs.usgs.gov/of/1999/0385/report.pdf
10. Glacial polish, Yosemite: https://par.nsf.gov/servlets/purl/10170095
11. https://arxiv.org/pdf/0903.4534
12. https://nps.gov/yose/learn/nature/lichen.htm
13. AGU 2015, paper 72765: https://studio.m-anage.com/agu/fm15/webprogram/Paper72765.html
