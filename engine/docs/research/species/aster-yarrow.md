# Showy goldeneye, Engelmann aster, showy fleabane, yarrow (the late summer meadow)

Species agent `sp-aster-yarrow`, 2026-12-25. Code: `layers/flowers/src/forms/aster_yarrow.rs`.
**measured**: the source gives it. **derived**: sum shown. **estimate**: my judgement. Not wired yet.

## What matters most

1. **Three of the four are missing.** The engine has goldeneye only. In aspen stands of the region yarrow is in 56%, Engelmann aster in 18%, showy fleabane in 13%, goldeneye in 3% [M]. So the late summer meadow and aspen floor are all yellow, where a visitor sees white and lavender daisies and flat white yarrow too.
2. **Goldeneye is far too common under aspen.** Entry in `col-herbs`: 5.0 x 0.38 x 0.45 = 0.86 plants per m2. Regional mean cover 0.06% [M] is 0.023 per m2 of my form: about 37 times fewer. (The swarm tip has 0.76.)
3. **Goldeneye blooms two to six weeks early below 2,300 m.** The engine moves every species 3.3 days per 100 m. The records of goldeneye show no such move (0.0): from 1,300 to 2,900 m it peaks in late August. At 1,900 m the `col-herbs` entry is in full flower from 30 June; records reach 10% on 12 July and the middle on 30 August. `place-meadow` is right that it must be out by 20 July at 2,850 m. No single window satisfies both: it needs its own slope (`DAYS_PER_100M`).
4. **The daisy shader would stain white and lavender rays orange** at the disc (`flowers.slang`, COMPOSITE slot 1: `float3(0.86, 0.58, 0.5)`, and `pet *= float3(0.90, 0.82, 0.8)`). Right for yellow heads only.

## Sizes

| Quantity | HEMU3 goldeneye | EUEN Engelmann aster | ERSP4 fleabane | ACMI2 yarrow | Kind, source |
|---|---|---|---|---|---|
| Stem height, dm | 2 to 10 (13) | 2 to 15.2; key: 6 to 15 | 1.5 to "9 cm" (misprint, dm) | 0.5 to 10 | measured [U] |
| Same, other sources | to 130 cm [H] | 50 to 150 cm [W], 60 to 150 [C] | 15 to 100 cm; mean 32 in sun, 40 in shade (Crested Butte) [E] | 30 to 100 cm [F]; 15 to 60 cm [R] | measured |
| Mean height of the form, cm | 62 | 82 | 46 | 45 | estimate inside the ranges |
| Stems per plant | several; form 2 to 8 | form 1 to 5 | **mean 15** (Gothic, Colorado) [E] | one or a loose cluster [R]; form 1 to 5 | fleabane measured, others estimate |
| Leaf length, cm | 1 to 8 (10) | 2 to 13.5; 5 to 10 [W] | stem 2 to 11, lowest 5 to 15 | 2 to 26, shorter upward | measured [U] |
| Leaf width, mm | 2 to 20 (25); 5 to 20 in var. *multiflora* [H] | text 3 to 16, key "often over 20" | stem 5 to 28 | not found; form 14 to 32 | measured [U], yarrow estimate |
| Leaf arrangement | mostly opposite | spiral, scales at the foot, largest mid-stem | spiral, smaller upward | spiral, cut two or three times | measured [U] |
| Heads per plant or stem | 6 to 30 and more a plant [H] | 1 to many a stem | 1 to 15 [U], to 20 and more [E] a stem | very many tiny ones | measured |
| Disc or involucre width, mm | 6 to 14 | 11 to 25 | 11 to 22 | heads 4 to 6 high | measured [U] |
| Rays | 10 to 14; 8 to 16 [H] | 8 to 23; 8 to 15 [C] | 75 to 150 | usually about 5 | measured [U] |
| Ray length, mm | 7 to 18 | 12 to 25 | 7 to 18 | 2 to 3.5 | measured [U] |
| Ray width, mm | 6 | 3.2 | 0.7 to 1 | 2.5 | fleabane measured [U], others estimate from photos |
| Open head, mm (mean) | 36; up to 38 [H] | 52; to about 60 [C] | 40; up to 50 [E] | flat cluster 45 to 105 | derived: disc + 2 rays. Yarrow estimate |
| Ring of rays filled | 0.88 | **0.36, gaps show** | 0.92 | 0.65 | derived: rays x width x 0.9 / ring |

- Engelmann aster leaf width: A Utah Flora contradicts itself (3 to 16 mm in the text, over 20 mm in the key). The form uses 9 to 27 mm.
- Yarrow's cluster width: a search extract of an NRCS sheet says 6 to 20 cm, but I could not open that sheet, so it counts as not found. I drew 4.5 to 10.5 cm from eight Wasatch photos.

## Cover and density

Aspen stands of Utah, Idaho, Wyoming, Nevada: share of 2,137 stands with the species and mean cover where present, measured [M], appendix F, column "all stands". Plants per m2, derived: mean cover / ground one form hides.

| | Stands (cover) | Mean cover | One form hides, m2 | Per m2 | Entry gives |
|---|---|---|---|---|---|
| ACMI2 | 56% (2%) | 1.12% | 0.0273 | 0.41 | 0.41 |
| EUEN | 18% (3%) | 0.54% | 0.0402 | 0.135 | 0.135 |
| ERSP4 | 13% (2%) | 0.26% | 0.0378 | 0.069 | 0.069 |
| HEMU3 | 3% (2%) | 0.06% | 0.0266 | 0.023 | 0.076 on purpose: 430 Wasatch records against 111 of the aster |

Goldeneye elsewhere, measured, all quoted in [H]: 3% cover on open and 1% on shaded south slopes in the Douglas-fir zone, Cache National Forest; 2.5% one year after fire in Gambel oak of the lower central Wasatch, none on the unburned site beside it. Full sun and burned ground is its place.
Meadow, oak, sagebrush and forest weights of all four: **estimate**, no plot data found.
Elevation in Utah, m, measured [U]: HEMU3 1,340 to 2,870; EUEN 1,950 to 3,200; ERSP4 1,760 to 3,420; ACMI2 1,070 to 3,750 (1,210 to 3,040 in [F]).

## Bloom

iNaturalist, research grade, 40.0 to 41.9 N, 112.1 to 111.0 W, position good to 200 m, height from the Open-Meteo elevation service. All such records, not only those marked as flowering (too few for aster and fleabane), so late days hold some seed heads: treat the end as soft. Day of year, 5 / 50 / 95%:

| | n | 1,700 to 2,100 m | 2,100 to 2,500 m | 2,500 to 2,900 m | Days per 100 m |
|---|---|---|---|---|---|
| HEMU3 | 342 | 178 / 242 / 278 | 192 / 237 / 272 | 202 / 236 / 271 | **-0.3**, used 0 |
| EUEN | 89 | (13 records) | 189 / 216 / 262 | 193 / 215 / 253 | 0.3 |
| ERSP4 | 108 | 182 / 196 / 220 | 176 / 199 / 239 | 186 / 213 / 250 | 1.9 |
| ACMI2 | 593 | 157 / 191 / 281 | 160 / 205 / 273 | 173 / 210 / 270 | 2.4 |

Slopes are the median of all pairwise slopes (Theil-Sen, pairs over 150 m apart). Independent check for yarrow: first flowers in Ephraim Canyon, Utah, 29 June at 2,179 m and 21 July at 3,078 m, measured [F]: 22 days / 9.0 = 2.4 days per 100 m.

| Window: first, full, full, last | HEMU3 | EUEN | ERSP4 | ACMI2 |
|---|---|---|---|---|
| Day at 2,300 m (`FLOWERING`) | 188, 210, 255, 276 | 190, 206, 228, 250 | 174, 190, 212, 232 | 165, 189, 226, 258 |
| Entry, for the engine's 3.3-day rule | 155, 177, 222, 243 | 164, 180, 202, 224 | 148, 164, 186, 206 | 139, 163, 200, 232 |

The entries are the same days brought to 1,500 m from 2,300 m (goldeneye from 2,500 m): right there, wrong away from it.

Leaves (`leafy`): **estimate**. Only yarrow's end is measured: dry on 25 September at 2,575 m, 8 October at 3,078 m [F]. Yarrow's flat heads stay up, dry and tan, after bloom (3 of 8 photos): `heads_dry`.

## Colours (linear Rec.709)

No spectrum of any of the four was found. Leaves lie inside the measured leaf range of `measured-optics.md` (G over R 1.2 to 1.6). Petals are **estimates** from 32 uncalibrated Wasatch photos, looked at only.

| Part | Value |
|---|---|
| Leaf: HEMU3 and ERSP4, EUEN, ACMI2 (woolly, greyer) | 0.085 / 0.118 / 0.044, 0.080 / 0.112 / 0.046, 0.105 / 0.135 / 0.068 |
| HEMU3 ray, disc | 0.76 / 0.50 / 0.014, 0.40 / 0.22 / 0.012 (engine values kept) |
| EUEN ray, disc | 0.72 / 0.71 / 0.69 ("white, drying pinkish" [U]), 0.60 / 0.40 / 0.030 |
| ERSP4 ray, disc | 0.47 / 0.36 / 0.60 (photos run from pale lilac to violet), 0.66 / 0.42 / 0.020 |
| ACMI2 ray, disc | 0.66 / 0.65 / 0.57, 0.52 / 0.50 / 0.36 (some plants pink [U]) |
| Dry yarrow head | 0.295 / 0.201 / 0.100, measured stand-in: cured grass |

## Wiring (for the collector, nothing here was compiled in the crate)

1. `forms/mod.rs`: `pub mod aster_yarrow;`. `species.rs`: replace the HEMU3 row by `aster_yarrow::HEMU3`. Append `ACMI2`, `EUEN`, `ERSP4` in this order. `col-herbs` uses 18 of 20 slots: with two free, take ACMI2 and EUEN.
2. `species.rs`, `bloom()`: own slope per species, then use `FLOWERING` (at 2,300 m) instead of the entry's days: `aster_yarrow::in_flower(w, doy, elev_m)`.
3. `flowers.slang`, both COMPOSITE lines of point 4 above: apply the orange tint only when the petal's blue is under 0.2.
4. `mesh.rs`, `composite()`: heads in a loose cluster on a real stem, not one tall stalk each. `per = heads_per_stem()` (3, 5, 1): heads `k` of one `k / per` share azimuth, lean and height; head `i` sits 0.09 m x sqrt((i + 0.5) / per) from the top at `i * 2.4` rad, 0.8 of that lower, on a thin stalk from 0.8 of the stem.
5. `head()`: Engelmann aster rays at 0.4 of today's width, to leave the gaps. Fleabane has 34 rays: use (2, 3) segments at the nearest level, or its 22 heads cost about 42,000 triangles.
6. Yarrow must **not** go through `umbel()` as it is: that draws cow parsnip's broad three-part leaves on 0.2 m stalks. It needs its own leaf: a 11 x 2.2 cm blade cut by `feather(v, u)` (18 segments a side, 55% filled; far levels: a plain blade at 0.55 of the width), 10 at the foot and 7 on each stem. The flat head can reuse `umbel()`'s dome loop with `parts` 18 and a rise of 0.1 instead of 0.33.

Until 4 and 6 are done, ACMI2 should stay out; EUEN and ERSP4 can go in with 1 and 3.

## Tests and far means

Std-only tests on the pod: 6 of 6 pass (2,000 plants for sizes, 1,000 for ground hidden). Seen to fail first on a wrong yarrow bloom day, wrong crown radii, a too short leaf and missing far means.
Mean colour of a plant in bloom from above, no shadows: HEMU3 0.412 / 0.299 / 0.028, EUEN 0.354 / 0.354 / 0.283, ERSP4 0.341 / 0.272 / 0.318, ACMI2 0.320 / 0.331 / 0.248. Cover at one plant per m2: 0.026, 0.039, 0.037, 0.027.

## Sources (all opened, except where noted)

- [U] Welsh and others 1987, *A Utah Flora*, Great Basin Naturalist Memoirs 9: [archive.org](https://archive.org/details/biostor-239408), as *Viguiera multiflora*, *Aster engelmannii*, *Erigeron speciosus*, *Achillea millefolium* (machine-read scan)
- [M] Mueggler 1988, *Aspen community types of the Intermountain Region*, USDA GTR INT-250: [archive.org](https://archive.org/details/CAT89906712)
- [H] Western Forbs, goldeneye: [BLM PDF](https://www.blm.gov/sites/blm.gov/files/uploads/HEMU3.pdf)
- [E] Western Forbs, aspen fleabane: [BLM PDF](https://www.blm.gov/sites/blm.gov/files/uploads/ERSP4.pdf)
- [F] FEIS, yarrow: [review](https://research.fs.usda.gov/feis/species-reviews/ACHMIL), read through a page summary
- [R] USU Extension, [western yarrow](https://extension.usu.edu/rangeplants/forbs-herbaceous/western-yarrow), read through a page summary
- [W] Waterloo Astereae Lab, [Engelmann's aster](https://uwaterloo.ca/astereae-lab/research/asters/eucephalus/doellingeria-eucephalus-engelmannii), read through a page summary
- [C] Colorado Wildbuds, [Engelmann's aster](https://coloradowildbuds.com/eucephalus-engelmannii.html), read through a page summary
- [iNaturalist API](https://api.inaturalist.org/v1/observations), taxa 77362, 1490928, 84732, 1105043; [Open-Meteo elevation](https://api.open-meteo.com/v1/elevation); read 2026-12-25
- Did not open, not used: NRCS yarrow sheets, BLM yarrow PDF, Flora of North America.
