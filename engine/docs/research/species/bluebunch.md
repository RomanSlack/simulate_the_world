# Bluebunch wheatgrass (PSSP6) and Sandberg bluegrass (POSE)

Agent sp-bluebunch, 2026-12-25. Form: `layers/grass/src/forms/bluebunch.rs`. Kinds: **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (judgement). Lengths are of the mean tuft unless a range is given.

## What the engine draws today, against the sources

| Quantity (PSSP6 unless noted) | Engine today | Measured or derived | Verdict |
|---|---|---|---|
| Leaves cured on 25 June, 1,400 m | 52 % | 0 to 24 % (D) | about 3 weeks too early |
| Longest stalk of a tuft: p10, p50, p90 | 0.52, 0.84, 1.23 m; 12 % of tufts above 1.2 m, the species maximum | plot height 0.24, 0.42, 0.65 m [1] | about twice too tall |
| Foot radius | 7 cm, 0.75 to 1.25 times | mean 3.9 cm, 2 to 12 cm, skewed [2] | twice too wide, far too even |
| Tufts per m2, foot of 2 cm or more | 9.2 | 9.8 [2] | right |
| Spacing between them | random | random (Clark-Evans 0.89) [2] | right, no new pattern needed |
| Flower stalks per tuft | 14 | 10.5, from 0 to 28 by year [3] | slightly high |
| POSE cover from above | about 0.7 % | median 6.7 % where present [1] | far too thin |
| POSE stalk height | 0.36 m (p50 of the longest) | plots 0.27 m [1] | slightly tall |
| POSE cured on 25 June | 85 % | 100 % (D) | slightly green |

"Engine today" heights are a small port of the `hs` lines of grass.slang (plant size 0.75 to 1.25, growth patches up to 72 % either way), 200,000 draws, not a render.

## Size, count, spacing

| Quantity | PSSP6 | POSE | Unit | Kind, source |
|---|---|---|---|---|
| Plot height, June (median; p10 to p90) | 43; 25 to 61 (n 60) | 27.5; 16 to 43 (n 76) | cm | M [1] |
| Plot height, June to August | 42; 24 to 65 (n 118) | 27; 12.5 to 42 (n 184) | cm | M [1] |
| Plot height by month, May / June / July / August | 31 / 43 / 40 / 40 | 24 / 27.5 / 24 / 30 | cm | M [1] |
| Leaf height, end of season, 16 years | 16.4 (11.4 to 21.0) | not found | cm | M [3] table 8, mean D |
| Flower stalk height, 14 years | 35.8 (18.0 to 45.5) | not found | cm | M [3] table 8, mean D |
| Whole plant, Utah | 30 to 76 | up to 30 | cm | M [4], [5] |
| Whole plant, species at large | 45 to 120 | stalks 20 to 35 | cm | M [6], [7] |
| Blade length | leaf height above | 2.5 to 7.6 [5]; 3 to 5 [7] | cm | M |
| Blade width | "commonly 1/16 inch" (1.6) [4]; 4 to 6 [6]; engine 3 kept | not found for this form; rolled; engine 1.2 kept | mm | M, choice E |
| Seed head length | 7.6 to 20 [6]; up to 15 [4]; 10 used | 2 to 7 [7]; up to 10 [5]; 5 used | cm | M, choice E |
| Seed head width | 6 | 8 | mm | E |
| Flower stalks per plant, mean of 1933 to 1940 | 10.5 (0 to 28.3) | 4.0 (0 to 13.2) | count | M [3] table 9, mean D |
| Tillers per tuft | 113 (medium tuft, Logan, Utah, wet year 1980) | 263 (SEM 33; 7 months old, greenhouse) | count | M [8], [9] |
| Leaves per tiller | not found | not found | | |
| Leaves per tuft | 110 | 110 | count | E, checked against cover |
| Foot radius: p25, p50, p75, p99.5 | 2.6, 3.3, 4.6, 12.0 (5,288 tufts) | 1.4, 1.9, 2.9, 7.3 (3,987 tufts) | cm | D from maps [2] |
| Tufts per m2 (p10, median, p90) | 9.8 (3, 9, 17) foot over 2 cm | 7.4 (1, 6, 15) over 1 cm; 19.5 of any size | per m2 | D [2] |
| Seedlings and scraps, foot under 2 cm | 26 | | per m2 | D [2] |
| Basal cover (mean; p5 to p95) | 2.0; 0.35 to 4.5 | 0.65; 0.02 to 2.0 | % | D [2] |
| Nearest neighbour, centre to centre (p25, p50, p90) | 7.8, 10.6, 24.3 (mean 13.2) | | cm | D [2] |
| Bare point to nearest PSSP6 edge (p50, p90, p99) | 8, 20, 33 | either grass: 6, 16, 26 | cm | D [2] |
| Pieces per tuft, by foot 2-3, 3-4.5, 4.5-7, over 7 cm | 2.1, 2.8, 4.1, 6.7 | | count | D [2] |
| Share of the foot outline that is living | 0.40, 0.32, 0.26, 0.22 | | | D [2] |

Method for [2]: mapped polygons of one species closer than 2 cm edge to edge count as one tuft (areas taken as circles); foot radius is the circle round all its pieces. 542 quadrat years, 26 quadrats. The site (Dubois, Idaho) is drier and higher than the Wasatch foothills, so our tufts may be larger.
Second count, read by sp-cheatgrass and not opened by me (figures of Bates and Davies 2019, [doi](https://doi.org/10.1016/j.rama.2018.07.015), 18 intact sagebrush sites in SE Oregon): POSE 29 plants per m2 and 6.3 % cover, bluebunch 5.5 per m2, all large bunchgrasses 8.0. So 12.6 POSE per m2 in the wiring below is the careful end.

POSE sits slightly closer to bluebunch than chance: 28 % of it within 3 cm of a bluebunch edge, against 19 % of random points.

## Cover, height above sea, aspect

Canopy cover, 461 BLM plots, 111.4 to 113.5 W, 39.8 to 41.3 N [1]; slope and aspect from Copernicus GLO-30 (D).

| Plots | n | PSSP6 cover, share of plots | POSE cover, share of plots |
|---|---|---|---|
| Native plots where it grows: mean (median, p10 to p90) | 82; 103 | 14.3 (10.7, 0.7 to 33) % | 9.4 (6.7, 2 to 19) % |
| below 1,450 m | 49 | 0.0 %, 0.00 | 1.9 %, 0.16 |
| 1,450 to 1,650 m | 171 | 1.1 %, 0.16 | 3.1 %, 0.40 |
| 1,650 to 1,850 m | 147 | 7.0 %, 0.48 | 5.8 %, 0.73 |
| 1,850 to 2,100 m | 68 | 10.7 %, 0.66 | 7.5 %, 0.84 |
| slopes over 10 degrees, north | 21 | 9.8 (se 2.5) % | 10.2 (se 2.6) % |
| slopes over 10 degrees, south | 24 | 12.9 (se 2.6) % | 6.3 (se 1.8) % |
| level ground under 5 degrees | 277 | 2.1 %, 0.17 | 3.3 %, 0.44 |

- **Aspect: no difference our plots can resolve** for bluebunch. At one site in the Columbia Basin it is much less common on south slopes, with larger tufts there [10]. I give no aspect factor.
- The low plots are 55 % introduced plants by cover, so their missing bluebunch reflects grazing and invasion, not the native state.

## Dates and height through the year

Dubois, Idaho, 1941 to 1947 means [3] table 1 (M). 1,400 m near Salt Lake: 22 days earlier (D: 3.5 degrees of latitude x 4 days, plus 250 m = 820 ft x 4 days per 400 ft, Hopkins' law [11]).

| Stage | PSSP6 Dubois | PSSP6 1,400 m | POSE Dubois | POSE 1,400 m |
|---|---|---|---|---|
| Growth starts | 5 April | 14 March | 30 March | 8 March |
| Flower stalks appear | 22 May | 30 April | 27 April | 5 April |
| Heads fully out | 14 June | 23 May | 15 May | 23 April |
| In bloom | 25 June | 3 June | 5 June | 14 May |
| Seed ripe | 19 July | 27 June | 26 June | 4 June |
| Plant begins to dry | 8 July | 16 June | 23 May | 1 May |
| Plant dried | 15 August | 24 July | 9 July | 17 June |

- Cured share on 25 June (D): straight line from drying to dried, 9 / 38 = 0.24. Second anchor: near Logan (1,460 m) in the wet year 1980 the green area of clipped plants still grew until mid-July [8]. So 0 to 0.24; entry 0.22. On 20 July: 0.89 by the dates, less in a wet year.
- Dates move by weeks between years: range of at least 20 days [3].
- Share of full leaf height (Dubois, read off figure 5, about 4 % either way): PSSP6 1 April 0.05, 5 May 0.58 (text), 24 May 0.88, 15 June 1.0. POSE leads: 0.75 on 25 April. `season()` and `sandberg_season()` hold the curves.

## Dead leaves of last year

- Bluebunch keeps them standing; taking them away before spring costs 28 % of the new leaf and stalk weight and 25 % of leaf length [12, citing Sauer 1978]. (M)
- Their share of a tuft: **not found** in a source I could open. The engine's 0.20 is kept (E). Photographs show them as a grey skirt at the foot, with the tawny sheaths inside.

## Colour

No measured spectrum of either species (`measured-optics.md`). Kept: greens inside the measured fescue and bluegrass range, straw 0.33 / 0.235 / 0.112 inside the measured cured-grass spread. POSE takes the same straw. Mean tuft on 25 June: PSSP6 0.175 / 0.160 / 0.081, POSE 0.302 / 0.219 / 0.112 (D, the engine's `clump_reflectance`).

## Wiring

1. `src/species.rs`: replace the PSSP6 and POSE entries by `BLUEBUNCH` and `SANDBERG`. POSE asks for head type 5; keep 1 until that exists.
2. Steppe profile: `slots: [("PSSP6", 0.35), ("POSE", 0.45), ("ACHY", 0.12), ("HECO26", 0.08)], density: 28.0`. That is 9.8 PSSP6 (measured), 12.6 POSE (E, between 7.4 and 19.5), others as today. `fill` must be fitted again: crowns shrink from 24 to 15 cm.
3. Uneven tufts, `shaders/grass.slang`. `a.z` is stored as `info.y`, so the vertex shader can find the same size without new storage:
```
static const float FOOT[17] = { .512,.545,.581,.617,.658,.693,.745,.793,.847,.911,.980,1.070,1.177,1.315,1.484,1.791,3.076 }; // mean 1
float tuft_foot_rel(uint seed) { uint r = seed >> 16; uint i = r >> 12; return lerp(FOOT[i], FOOT[i + 1u], float(r & 0xfffu) / 4096.); }
// place_cs, sp == PSSP6 or POSE: f = tuft_foot_rel(a.z)
//   hs  = 1.02 * pow(f, .3) * (.8 + .4 * hashf(a.w)) * (1. - .69 * water.y);   instead of (.75 + .5 * hashf(a.z)) ...
//   nl, nc: S.count.xy * min(.82 * pow(f, 1.5), 3.)                             leaves and stalks grow with the foot
// blade_vertex: rad = S.shape.w * f * sqrt(r2);                                 instead of S.shape.w * sqrt(r2) * hs
//   and use the same scaled counts where S.count.x and S.count.y set the widening.
```
   Beyond 3 times the mean count a tuft would be drawn with 128 blades several times too wide, so the cap stays. The table is PSSP6's. POSE's smallest tufts are up to 15 % smaller against its mean, from the ninth step on the two agree within 7 %; one table is enough for a first picture.

## Sources

1. BLM AIM terrestrial species indicators (public), box above, public plots only (`$STW_DATA/refs/ecology/public`), zero heights left out. [Service](https://services1.arcgis.com/KbxwQRRfWyEYLgp4/arcgis/rest/services/BLM_Natl_AIM_Terrestrial_Species_Indicators_Public/FeatureServer/6)
2. Zachmann, Moffet, Adler 2010, mapped quadrats in sagebrush steppe, Ecology 91:3427, `allrecords_cover.csv`. [Data](https://doi.org/10.6084/m9.figshare.3550215.v1)
3. Blaisdell 1958, USDA Technical Bulletin 1190. [PDF](https://ageconsearch.umn.edu/record/157397/files/tb1190.pdf)
4. USU Extension, [bluebunch wheatgrass](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/bluebunch-wheatgrass.php)
5. USU Extension, [Sandberg bluegrass](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/sandberg-bluegrass.php)
6. USDA NRCS Plant Guide, [PSSP6](https://plants.usda.gov/DocumentLibrary/plantguide/pdf/pg_pssp6.pdf)
7. USDA NRCS Plant Guide, [POSE](https://plants.usda.gov/DocumentLibrary/plantguide/pdf/pg_pose.pdf) (values of the small form, *P. sandbergii*)
8. Caldwell and others 1981, Oecologia 50:14-24, site 4 km from Logan, Utah. [PDF](https://rangelandsgateway.org/sites/default/files/2021-01/cwgsp-1983-168-178.pdf)
9. Greenhouse study, Reno, Plants 8(6):166. [Paper](https://mdpi.com/2223-7747/8/6/166)
10. Parker and others, [preprint](https://ecoevorxiv.org/repository/object/5067/download/11457); Shriver and others, [preprint](https://ecoevorxiv.org/repository/object/4348/download/8733)
11. Alabama Extension FOR-2102, [Hopkins' law](https://www.aces.edu/wp-content/uploads/2021/07/FOR-2102-UsingHopkinsLaw_061421L-G.pdf)
12. Anderson 1991, BLM review. [PDF](https://archive.org/download/bluebunchwheatgr45ande/bluebunchwheatgr45ande.pdf)

Refused or down tonight, so not used: FEIS, Flora of North America, Jepson eFlora, NRCS ecological site descriptions, Journal of Range Management PDFs, Hanford biomass papers.
