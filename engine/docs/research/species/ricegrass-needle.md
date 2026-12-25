# Indian ricegrass (ACHY) and needle-and-thread (HECO26)

Bunchgrasses of sandy and gravelly benches. Code: `layers/grass/src/forms/ricegrass_needle.rs`. Written 2026-12-25 by `sp-ricegrass-needle`.

**M** measured (the source gives it), **D** derived (sum shown), **E** estimate. "Engine" is `layers/grass/src/species.rs` at 40c8a450. The engine draws a leaf at 0.38 to 1.22 and a stalk at 0.62 to 1.17 times the entry, times plant size 0.75 to 1.25, so the mean leaf is 0.80 and the mean stalk 0.895 of the entry.

## What is wrong today, worst first

1. **Needle-and-thread heads are thin columns.** The drawn threads are 9 cm long (median, 11 at most) but stay within 13 degrees of the stalk, in a strip 5 cm wide that narrows to its tip, without glumes. A real head opens to about 23 cm and widens upwards. Area per head without the stem, from a CPU port of `stalk_cover`: 3.2e-4 m^2 near and 1.7e-4 far, against 1.6e-3 grown here: 5 to 10 times too little.
2. **Both are drawn mostly cured on 25 June** (0.62 and 0.70). Ricegrass with ripe seed still has green stalks and mostly green leaves (photos 1, 3); needle-and-thread on sandy ground only starts drying at the leaf tips on 25 June and passes 25% dry on 19 August (NDSU).
3. **Ricegrass threads are too thick**: 1.5 mm, where the largest measured diameter is 1 mm.
4. **Ricegrass heads carry about 14 seeds in a cone**; a real head has about 35 in a round, open cloud. Same port: 3.7e-4 m^2 near and 8.4e-4 far, against 8.8e-4 grown here: the far mean is right, the near head too empty. Both head types change area by a factor of about 2 where the cut head fades to its `mean` (.16, .06), in opposite directions (hard rule 4).
5. **Heads are tan; ripe ones are cream (ricegrass) and silver (needle-and-thread).**

## Indian ricegrass

| Quantity | Value | Engine | Kind | Source |
|---|---|---|---|---|
| Culm height | 25 to 70 cm | mean 40 cm | M | [1], [2] |
| Plant height, two Nevada sands | mean 28.5 (17 to 39.8) and 78 (60.7 to 120.2) cm | | M, n = 10 each | [3] |
| Entry `culm_m` | 0.47 (mean drawn 0.42, all 0.22 to 0.69) | 0.45 | D | [1] |
| Leaf length | 5 to 30 cm (2 to 12 in), often nearly as long as the culms | mean 22 cm | M | [4], [5] |
| Blade, rolled | 0.1 to 1 mm in diameter; entry 0.7 mm | 1.5 mm | M; mean E | [1], [2] |
| Panicle | 9 to 20 cm long, 8 to 14 cm wide | 14.5 x 10 cm | M | [1] |
| Longest branch | 3 to 15 cm | 4.6 cm | M | [1] |
| Branching | forks in two, ending in pairs of pedicels, one spikelet each, the shorter pedicel half as long | unforked | M | [2] |
| Branch angle from the stalk | median 48, 5 to 95%: 26 to 76 degrees | 39 | E (photo 2); no source gives angles | |
| Spikelets per head | 34 (24 to 43) | about 14 | E: about 35 counted on one head in photo 2 | |
| Glumes | 5 to 8 mm, stay after the seed falls | 6.8 mm | M | [4], [5] |
| Seed | 2 to 3 mm, black-brown with white hairs, one per spikelet | none | M | [1], [2] |
| Seeds per plant | mean 694 (35 to 2,457) and 2,001 (210 to 4,544) | | M, n = 10 each | [3] |
| Flowering culms per tuft | 26 (8 to 44); 694 / 35 = 20, 2,001 / 35 = 57 | 20 | D | [3] |
| Leaves per tuft | 100 | 60 | E: makes up for the thinner blade, stays under the 128 blade cap | |
| Crown radius | 0.20 m: a vase about as wide as it is tall | 0.15 | E (photos 1, 3) | |
| Lean of leaves | 0.10 to 0.60 rad | 0.15 to 0.50 | E (photo 1) | |
| Tufts on sand | about 1 per m^2 mixed (photo 3), 2 to 4 in a pure stand (photo 4) | 3.5 in the steppe | E, counted by eye | [3] |
| Elevation in Utah | 3,000 to 10,000 ft | | M | [5] |

## Needle-and-thread

| Quantity | Value | Engine | Kind | Source |
|---|---|---|---|---|
| Seed stalks | 1 to 3 ft (30 to 91 cm); mean 45 cm at most in 8 years in North Dakota | mean 49 cm | M | [6], [7] |
| Entry `culm_m`, awns included | 0.60 (mean drawn 0.54 = 45 cm + about 10 cm of awn) | 0.55 | D | [7] |
| Leaf length | 10 to 30 cm; mean height at most 21 to 29 cm | mean 20 cm | M | [7] |
| Blade | 1 to 3 mm flat, rolls inward when dry; another flora: about 1.6 mm (1/16 in), tightly rolled | 1.5 mm | M | [7], [8] |
| Entry `width_m`, rolled | 1.0 mm: 1 to 3 mm rolled once is 0.3 to 1.0 mm, loosely up to 1.6 | 1.5 mm | D | |
| Basal diameter | usually under 4 in (10 cm); entry 8 cm | 8 cm | M | [6] |
| Panicle without awns | 4 to 8 in (10 to 20 cm) | | M | [6], [9] |
| Awn | 4 to 5 in [6], 10 to 13 cm [7], 4 to 8 in [9]; form 10 to 16 cm | 9 cm, at most 11 | M | |
| Glumes | 3/4 to 1 in (19 to 25 mm), papery, stay on the plant | none | M | [6] |
| Spikelets | 1 or 2 per main branch | 1 | M | [9] |
| Spikelets per head | 15 (8 to 24); about 14 on a scanned head | about 16 hairs | E (photo 5) | [9] |
| Head with awns | 30 x 23 cm, 55% of the stalk | 14 x 5.5 cm, 28% | D from the form; the scan has the same ratio (0.8) | |
| Vegetative tillers per tuft | 20 (2012, drought) and 52 (2013) | | M, read off a chart | [10] |
| Leaves per tuft | 80: 36 tillers x 2 full leaves ([7]: rarely more than 2) + stalk leaves | 40 | D | |
| Flowering culms per tuft | about 2 in both years at Miles City, Montana; entry 6 (0 to 12) | 12 | M; entry E, between that and the 8 to 10 seen in photo 6 | [10] |
| Crown radius, lean | 0.18 m; 0.20 to 0.95 rad: leaves fan almost to the ground | 0.12; 0.20 to 0.60 | E (photo 6) | |
| Basal cover, ungrazed or rested sandy prairie | 1.75 to 4.72% | | M | [7] |
| Tufts in a pure stand | 3.4 to 9.3 per m^2 (cover / 0.0051 m^2 per tuft) | 2.3 in the steppe | D, prairie; the drier benches carry fewer | |
| Elevation in Utah | 4,000 to 7,500 ft, on alluvial fans, sandy benches, gravelly foothills | | M | [6] |

## Calendar at 1,400 m

| | green-up | heads out | ripe | half cured | cured |
|---|---|---|---|---|---|
| ACHY | 26 Mar (E) | 25 May | 25 Jun | 11 Jul (E) | 13 Aug (E) |
| HECO26 | 21 Mar (E) | 6 Jun | 9 Jul | 24 Jul (E) | 28 Aug (E) |

- **HECO26 (D).** Dickinson, North Dakota [7]: heads emerge 9 June, flower 23 June, seed mature 22 July (earliest 2 July), shed 16 to 26 July. Hopkins' rule is 4 days per degree of latitude and per 400 ft [11]. From 46.9 N, 750 m to 40.8 N, 1,400 m: -24 + 21 = **-3 days** (Dickinson's position is from memory). Check: seed collected wild at 1,609 to 1,652 m in Yellowstone late July to mid August [12] gives 1 to 22 July here.
- So on **25 June the awns are out, straight and green to pale**. The silver weeks are about 1 to 23 July; the papery glumes stay silver after that. Upslope: 3.3 days later per 100 m. Uncertain by about 10 days.
- **ACHY.** Blooms May to July in Utah [13]; its seed heads fill the meadows in June at 6,000 ft on the Colorado Plateau [14], which moves 3 days earlier here by the same rule (38 N assumed). Commercial harvest early July to early August [15]. The day itself is E.
- Curing half dates are E: [16] only says needle-and-thread "goes dormant in early to mid-summer" in the west, [5] that ricegrass cures well and its lower parts "remain somewhat green".

## Colour (linear Rec.709)

| | Value | Kind |
|---|---|---|
| Green thread leaf | 0.085 / 0.107 / 0.046, T 0.058 | D: `grass_fescue` in `measured-optics.md`, the only rolled bunchgrass leaf measured |
| Green stalk | 0.110 / 0.139 / 0.060 | E: 1.3 x leaf |
| Ricegrass head, ripe | 0.41 / 0.345 / 0.235 | E: G/R 0.82, B/R 0.58 of sunlit glumes in photo 2 |
| Needle head, 25 June; ripe | 0.254 / 0.253 / 0.133; 0.42 / 0.375 / 0.27 | E: G/R 0.93, B/R 0.67 of glumes and awns in photo 7 |

The photos are not colour calibrated and no spectrum of glumes or awns was found. The brightness is set just above the brightest tenth of measured clean cured grass (red 0.385).

## Not found

Branch angles; seeds per head as a measured mean; culms per ricegrass tuft; tuft density on Utah sand; branch and awn thickness (0.25 mm assumed); reflectance and transmittance of glumes and awns. FEIS, Flora of North America, Kew GrassBase, the USGS vegetation classification and the Utah ecological site descriptions refused or failed to load, so nothing here cites them.

## Wiring

`species.rs`: replace the two entries by `forms::ricegrass_needle::{ACHY, HECO26}`. Thread width and leaf count belong together. `ACHY.crown_r_m` grows by a third, so at 23 plants per m^2 take its share in "drained flats" from 0.15 to about 0.06 (1.4 per m^2) and HECO26 from 0.10 to 0.07 (E).

`grass.slang` (constants checked for area in the CPU port, **not rendered**):

- `HEAD_WIDTH`: `{ 0.0, 0.0075, 0.11, 0.235 }`. `head0` for type 3: 0.45 instead of 0.72, in `blade_vertex` and `stalk_cover`.
- `stalk_cover`, type 2: `pitch` .0085 (34 spikelets in 145 mm), `reach` `.055 * (.35 + .65*h) * (1.0 - .45*t) * smoothstep(0, .06, t)`, spikelet radius .0012 instead of .0017, `mean` .11. Port: 8.9e-4 m^2 near, 8.8e-4 far; target 8.8e-4.
- `stalk_cover`, type 3: `pitch` .039, `rise` 2.5, `reach` `.090 * (.35 + .65*h) * (.25 + .75*t) * smoothstep(0, .06, t)` (the awns fan outwards), `hair` half width .0003, `mean` .075, and a pale glume as in type 2: `e = float2(d, (ax - reach*(.15 + .20*h))/slope*.12)`, radius .0016. Port: 1.65e-3 near, 1.64e-3 far; target 1.64e-3.
- The stalk below `head0` should take `CULM_GREEN`, not `S.head`, on 25 June.
- By date: `heco_head_color(day, elev)` and `phase(..)`; `achy_head` and `heco_head` grow the true shapes if near heads ever become geometry.

## Sources

1. [Utah Valley University, *Achnatherum hymenoides*](https://uvu.edu/crfs/native-plants/achnatherum-hymenoides.html)
2. [BLM Mojave Desert plant guide, Indian ricegrass](https://blm.gov/sites/default/files/docs/2025-02/Mojave-Desert-Plant-Guide-Indian-Ricegrass.pdf), citing Barkworth. Photo 1: its figure 1 (plant), photo 2: its figure 2 (heads)
3. [Ezzell, Clements, Harmon, Weltz 2009, USDA ARS poster](https://ars.usda.gov/ARSUserFiles/20600500/RehabposterSRM/2009%20Seed%20Polymorphism%20in%20Two%20Western%20Nevada%20Indian%20Ricegrass%20Communities.pdf). Photos 3 (Flanigan or Nixon tuft in seed) and 4 (pure stand, Nixon)
4. [Yavapai County, University of Arizona, *Achnatherum hymenoides*](https://yavapaiplants.extension.arizona.edu/achnatherum-hymenoides)
5. [Utah State University Extension, Indian ricegrass](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/indian-ricegrass.php)
6. [Utah State University Extension, needle-and-thread](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/needle-and-thread.php)
7. [Manske 2017, Autecology of needle and thread, NDSU DREC 17-1157](https://ndsu.edu/agriculture/sites/default/files/2022-10/Needle_and_Thread.pdf)
8. [Yavapai County, *Hesperostipa comata*](https://yavapaiplants.extension.arizona.edu/hesperostipa-comata)
9. [Minnesota Wildflowers, *Hesperostipa comata*](https://www.minnesotawildflowers.info/grass-sedge-rush/needle-and-thread-grass). Photos 5 (panicle scan, 24 June), 6 (tuft, 6 July), 7 (ripe head, 28 July 2013)
10. [American Journal of Botany 104: 915-923, 2017, figure 1](https://ars.usda.gov/ARSUserFiles/30300500/Publications/2017%20American%20J%20of%20Botany%20104%20915-923.pdf)
11. [Vitasse et al., PNAS, on Hopkins' bioclimatic law](https://pmc.ncbi.nlm.nih.gov/articles/PMC5798366)
12. [Winslow 2002, propagation protocol for *Stipa comata*](https://rngr.net/npn/propagation/protocols/poaceae-stipa-2182)
13. [Utah State University restoration tool, Indian ricegrass](https://extension.usu.edu/ecorestore/assessment-tool?plant=58)
14. [University of Colorado, a close look at Indian ricegrass, 2023](https://www.colorado.edu/asmagazine/2023/09/18/close-look-indian-rice-grass)
15. [USDA NRCS plant guide, Indian ricegrass](https://plants.usda.gov/DocumentLibrary/plantguide/pdf/pg_achy.pdf)
16. [USDA NRCS plant guide, needle-and-thread](https://plants.usda.gov/DocumentLibrary/plantguide/pdf/pg_heco26.pdf)
