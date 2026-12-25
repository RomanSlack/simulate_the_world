# Ophir Shale (Middle Cambrian): the soft band between the Tintic cliffs and the limestones

Form in code: `layers/geology/src/forms/ophir.rs`. Marks: **M** measured (the source gives it), **D** derived (sum shown),
**E** estimate. Colours are linear Rec.709. Written 2026-12-25 by `rock-ophir`.

## What it looks like in the land, in one paragraph

Not a cliff and, near Mount Olympus, hardly a bench either: a band about 75 m wide on the map that is 5 to 6 degrees gentler than the
rock on both sides, half as rough at every scale from 1 to 8 m, almost without bare rock (1.7%), and covered with
broadleaf brush and forest where the quartzite and the limestones beside it carry conifers. From a distance the plants
show it, not the rock. Bare shale is seen in cuts, gullies and small scars: thin chips and slabs, olive to rusty brown, on their own fines.

## Where, and how thick

| quantity | value | mark | source |
|---|---|---|---|
| place near Olympus | slope north of Mount Olympus and Neffs Canyon, 12 mapped polygons, UTM 12N E 432500 to 436500, N 4501600 to 4502700 | M | [1] |
| area there | 64.7 ha | D (polygon sum) | [1] |
| mean width on the map there | 76 m (2 x area / outline length; low, since faults cut the band) | D | [1] |
| other outcrops | upper City Creek and Mill Creek (Fort Douglas quadrangle), and a faulted string from Mill Creek over Big and Little Cottonwood to Alta | M | [2], [3] |
| thickness, Olympus and Neffs | 50 to 75 m undeformed; strongly thickened and thinned by faults or sliding | M | [1] |
| thickness, City Creek | 70 to 105 m from the map; 120 m in an older report | M | [2], [1] |
| thickness, Big and Little Cottonwood | 125 m (420 ft) | M | [3], [4] |
| lower shale / middle limestone / upper shale | 240 / 80 / about 100 ft of 420, so 0.571 / 0.191 / 0.238 | M, shares D | [4] |
| same members, City Creek | 250 / 80 / about 70 of 400 ft | M, last one D | [9] |
| same members, Ogden | 40 to 100 / 6 to 20 / 40 to 80 m | M | [5] |
| base | gradational over about 10 m, quartzite beds between shale | M | [5] |

The member shares are the Cottonwoods'. Nobody gives them for Olympus.

## The rock

| quantity | value | mark | source |
|---|---|---|---|
| lower member | fissile olive green shale near the base; the middle less fissile, a little sandy, partings spangled with mica, bedding wavy and lumpy; the top 5 to 6 m fissile again and darker | M | [4] |
| middle member | light blue-grey limestone, thin wavy siliceous laminae about 2 inches (51 mm) apart, each a small fraction of an inch; weather orange-tan; a thin ledge between two slopes | M | [4], [1], [5] |
| lamina thickness in code | 2.5 to 7.5 mm | E | |
| upper member | breaks into thin slabs, none flaky like the lower | M | [4] |
| upper member, East Tintic | parallel-sided splinters 1/4 to 1/2 inch (6 to 13 mm) thick, 2 to 4 inches (51 to 102 mm) long: "pencil shale"; not seen in the other members | M | [6] p. 22 |
| pencils in [6] figure 8 | 28 clear pieces: length 52 / 82 / 133 mm, width 9 / 16 / 35 mm, length over width 2.9 / 5.2 / 8.3 (10 / 50 / 90%); 38 pieces per m2, 7% of the ground | D: measured by eye on the scan, hammer taken as 30 cm, no perspective; leans to large pieces | [6] |
| splitting terms | papery up to 2 mm, shaly 2 to 10 mm | M | [7] |
| chip size of the lower member | not found. Code: most cover from 8 to 32 mm | E, by analogy with 1 to 20 mm chips on the Rose Hill shale, Pennsylvania | [8] |
| slab size of the upper member, pencil share (2 in 5 patches of 8 m) | not found | E | |
| joints | regular and clean-cut only where baked near Alta ("blocky shale"); spacing not found | M / not found | [4] |
| cleavage | spaced cleavage and tight folds in the Ogden area; spacing not found | M / not found | [5] |
| bedding near Olympus | dips 40 to 65 deg toward 334 to 351 | as already in `geology/src/lib.rs`, not checked here | |

## Colour

| what | words | linear rgb | mark |
|---|---|---|---|
| lower, fresh | dark olive green to dull bluish green [4]; greyish green, light to dark grey [2] | 5Y 5/2 0.221 0.192 0.120; 10GY 5/2 0.155 0.209 0.151; 5Y 4/2 0.139 0.116 0.066 | words M, chip chosen E, rgb D |
| lower, weathered | reddish brown iron oxide coat, on the surface only [4]; flesh to dusky brownish red chips [6] | 5YR 4/4 0.211 0.096 0.050 | same |
| upper, weathered | yellowish brown, deep into the rock [4] | 10YR 5/4 0.288 0.176 0.078; 10YR 6/2 0.359 0.283 0.204 | same |
| upper, fresh | pale brownish or greenish grey, rarely seen [4] | 5Y 6/2 0.330 0.293 0.192 | same |
| check | brown and buff shale chips, 7 spectra | 0.255 0.209 0.169 (10 to 90%: 0.174 0.134 0.105 to 0.366 0.307 0.254) | M, `measured-optics.md` |
| bare ground, far mean (`mean_colour`) | lower flakes, 61% chips | 0.222 0.168 0.106 | D, with E weights |
| | upper slabs, 59% | 0.272 0.201 0.124 | same |
| | upper pencils, 64% | 0.275 0.204 0.126 | same |
| sheen | locally metallic, from mica on the partings [2] | roughness 0.45 on partings, 0.9 on fines | words M, numbers E |

Munsell to linear: renotation table (`real.dat`, RIT), Y x 0.975, Bradford from C to D65. The same sum gives 10YR 5/2 as 0.243 0.185 0.128, the value
`raw/soils/colours.jsonl` already has.

## The row (`FORMATION`, struct of ADR 0253)

| field | value | mark |
|---|---|---|
| beds p10 / median / p90 | 0.002 / 0.01 / 0.20 m | E. Bounds from words: "thinly laminated to medium-bedded" [2], papery 2 mm and shaly 10 mm [7] |
| bed dip | 47.4 toward 342.5 | D: mean of 10 map symbols on the Tintic just below, read by `col-rocks` from [1]; the contact is conformable. Not measured on the shale |
| bed dip in the Cottonwoods | not looked up | |
| joints | square to the bedding, across and along the strike, 0.05 to 0.6 m apart, open 0.5 to 10 mm | E, all of it. No source gives spacing or direction |
| block: length p10 / median / p90 by area | 10 / 17 / 42 mm, middle 0.59, short 0.09 of the long axis | E, the chips of the form (tested within 25%) |
| roundness | 0.15 | E ("angular", [8]) |
| fresh, weathered, stained | see "Colour": 10GY 5/2; the olive and pale chips by weight; 5YR 4/4 | words M, chips E |
| shares fresh / stained / varnish / dark lichen / green lichen | 0.07 / 0.20 / 0 / 0.02 / 0.01 | E: the face sheds chips too fast to grow over |
| rough, over 1 m | 2 / 6 / 15 mm | E |

- (a) Map symbols: `Co` on UGS M-285DM and OFR-767, "Ophir Formation". The state map cannot tell it here: it gives carbonate or loose ground.
- (b) Exposed: "poorly exposed" on the slope north of Mount Olympus and in Neffs Canyon [1]; upper City Creek and Mill Creek as vegetated swales with the limestone member as a marker bed [2]; best in the Cottonwoods and around Alta, where heat hardened it [4].
- (c) At 500 m: a smoother, gentler strip of broadleaf brush between two rocky, conifer-dark strips, with now and then the thin grey ledge of the limestone member inside it.
  At 5 m: a litter of flat olive and rusty chips, not blocks.

## Slope, cover and roughness against the neighbours

All **D** by this lane from public data. Slope: USGS 3DEP 1/3 arc-second on a 5 m grid, smoothed over 15 m. "Beside" is within 150 m of the band.

| Sugar House quadrangle [1] | Ophir | Tintic beside | limestones beside (Maxfield, Fitchville, Gardison) |
|---|---|---|---|
| area, ha | 64.6 | 60.4 | 42.4 |
| slope, 5 / 25 / 50 / 75 / 95% | 19 / 25 / **30** / 35 / 40 | 27 / 32 / **35.5** / 39 / 44 | 24 / 31 / **35** / 38 / 42 |
| steeper than 35 deg | 24% | 55% | 49% |
| steeper than 45 deg | 1% | 3% (18% over all mapped Tintic) | 2% |
| broadleaf / conifer forest (NLCD 2021) | **62 / 28%** | 23 / 74% | 28 / 60% |
| June NDVI | 0.74 | 0.71 | 0.68 |
| bare rock in the engine's field | 1.7% | 4.2% | 2.5% |

- Polygon by polygon the median slope is 3.0 deg below the Tintic beside it (gentler in 9 of 10) and 3.3 below the limestones (8 of 10). The broadleaf share is
  higher than on the Tintic in only 5 of 10: the 62% comes from the large polygons. It is a tendency, not a switch.
- **The slope rule does not hold everywhere.** City Creek and upper Mill Creek [2]: Ophir 31.2, Tintic beside 30.7, limestones 32.5 deg. Mill Creek to Alta, 1:100,000 [3]:
  30.0 against 32.7 and 33.8 (map lines there are tens of metres off, which blurs it).
- North-facing ground only (Olympus): 29.5 against 36.1 and 35.2 deg, so aspect does not explain the difference.

Lidar at 1 m (2013, `lidar_canopy/v2/chm1m/433_4501`; 4.3 ha of Ophir and 12.8 ha of Tintic beside, one tile):

| | Ophir | Tintic beside |
|---|---|---|
| cover over 3 m / 0.5 to 3 m / lower | 45 / 19 / 36% | 33 / 24 / 43% |
| height of the cover over 3 m, 50 / 90% | 4.8 / 7.5 m | 4.4 / 7.5 m |
| slope at 1 m, 10 / 50 / 90% | 24 / 32 / 38 deg | 29 / 36 / 43 deg |
| steeper than 45 deg | 0.6% | 5.9% |
| rms height off the local plane at 1, 2, 4, 8, 16, 32 m | 0.032, 0.077, 0.158, 0.378, 0.98, 2.60 m | 0.065, 0.161, 0.335, 0.716, 1.67, 4.01 m |
| ratio | 0.49, 0.48, 0.47, 0.53, 0.59, 0.65 | 1 |

Roughness below 1 m: not found; the code has only what the chips give (thickness 0.5 to 25 mm, tilt up to 10 deg, E).

## Soil and plants

Survey units on the 64.6 ha (gNATSGO and SSURGO, `raw/ecology/gnatsgo`, `raw/ecology/sda`, `raw/soils`), **M**, shares **D**:
Gappmayer-Wallsburg association, very steep 50%; Harkers soils 19%; Fewkes-Hades 14%; Dromedary-Rock outcrop 12%.

- Topsoil 13 to 36 cm of very cobbly to cobbly loam, 20 to 24% clay. Gappmayer: 43% stones by volume (6% 2 to 5 mm, 17% 5 to 75 mm, 20% 75 to 250 mm), from limestone, sandstone and shale: wash from the neighbours lies over the shale.
- Dry colour 10YR 6/3 (Gappmayer), 4/2 (Wallsburg), 3/2 (Horrocks, Harkers). `FINES` is the first three by share: (35 x 0.3875 + 25 x 0.089 + 30 x 0.1556) / 90 = 0.227, same for g and b.
- Plants listed (share of yearly growth): Gappmayer and Harkers Gambel oak 30 to 40%, mountain snowberry 10%, serviceberry, elk sedge, slender wheatgrass; Wallsburg big sagebrush and bluebunch wheatgrass 20% each; Dromedary snowberry 20%, aspen 10%.
- "Heavily vegetated swales" [2], "brush-covered slopes" and "covered slopes with shale float" [5].

## What the engine draws today

1. **The band is not there.** On the mapped Ophir the rock field's lithology is 68% carbonate, 32% unconsolidated, 0% `shale-mudstone` (City Creek 85% carbonate). Its source is the 1:500,000 state map.
   Tintic polygons: 53% quartzite, 30% carbonate, 17% unconsolidated.
2. `shale-mudstone` (id 4) is made for the Big Cottonwood argillite: `rockface.slang` mean about 0.160 0.123 0.101 (D from the palette), red over green 1.30. Against the measured brown shale it is 37 to 41% too dark. `talus.slang` uses 0.15 0.12 0.10.
3. Its shape is the quartzite's: joint blocks of 0.06 to 32 m with steps up to 6 m. No chips, slabs or bedding.

## Tests

`tools/remote sh -c 'nice -n 10 rustc --edition 2024 -O --test layers/geology/src/forms/ophir.rs -o /tmp/ophir && /tmp/ophir'` (7 s): 10 of 10 pass on the pod, 2026-12-25. Four broken versions (darker tone, short pencils, laminae 25 mm apart, wrong member shares) each fail the test meant for them (run just before the bed colours went in). A CPU picture of the three habits, with a simple light and not an engine render: `/data/stw/swarm/live/rock-ophir-01-chips-cpu.jpg`. One fault only the picture showed: chips with fully independent colours look like terrazzo. So 70% of a colour now comes from the bed under it, in patches of about half a metre (E).

## Wiring (for col-rocks)

```rust
// layers/geology/src/lib.rs
// first line of ophir.rs after its doc comment: use crate::formation::*;
pub mod forms { pub mod ophir; }
```

- **Lithology.** `col-rocks` gives the band code `4 | 1 << 4` ("ophir") from the 24k polygons (`tools/build_formation.py`, ADR 0253): use that. Row: `(4, 1, (forms::ophir::FORMATION, rock_cells))`.
  Until that map is in, nothing of this can be seen, because class 4 does not occur on the band.
- Class 4 has no satellite end member in the rock field (`index.json` has quartzite, carbonate and granite), so the colour must come from the row, not from a ratio to a class mean.
- **Rock is 1.7% of this ground.** The right colour changes close views and scars; from afar the band shows by its plants and its smoother ground.
- `rock_face` for this formation: skip the block levels over 1 m, halve the relief below that (`RELIEF_RATIO`).
- **Close:** port `sample`. As written it reads 9 cells x 8 slots x 5 classes, for tests only. In a shader draw at most the two classes just above the pixel and take the closed form for the rest:
  a class laid with `lay` covers `1 - exp(-lay)` of what is left, with the palette mean.
- **Plants:** `LAND` against `LAND_TINTIC` as targets for the ecology lanes, not a rule to paint with.
- `band_slope` is for generated terrain only. The surveyed ground already has the band's slope: do not flatten it again.

## Sources (all opened)

1. McKean, UGS Map 285DM, Sugar House quadrangle, 1:24,000: unit text and polygons from the UGS [map service, layer 3177](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer/3177); [plate 2](https://ugspub.nr.utah.gov/publications/maps/m-285/m-285plate2.pdf).
2. UGS Open-File Report 767, Fort Douglas quadrangle, [pdf](https://ugspub.nr.utah.gov/publications/open_file_reports/ofr-767/ofr-767.pdf), p. 21; polygons layer 3970.
3. Bryant 1990, USGS I-1944, 1:100,000, through [Macrostrat](https://macrostrat.org/api/v2/geologic_units/map?strat_name_id=1473&format=geojson_bare&scale=large) (source 251). The map sheet itself was not opened.
4. Calkins and Butler 1943, USGS Professional Paper 201, [pdf](https://pubs.usgs.gov/pp/0201/report.pdf), p. 13 and 14; member thicknesses from the [Geolex summary](https://ngmdb.usgs.gov/Geolex/UnitRefs/OphirRefs_9682.html).
5. Yonkee and Lowe 2004, UGS Map 200, Ogden quadrangle, [pdf](https://ugspub.nr.utah.gov/publications/geologicmaps/7-5quadrangles/m-200.pdf).
6. Morris and Lovering 1961, USGS Professional Paper 361, East Tintic Mountains (100 km southwest), [pdf](https://pubs.usgs.gov/pp/0361/report.pdf), p. 19 to 22.
7. McKee and Weir 1953, terminology for stratification, [USGS TEI-269](https://pubs.usgs.gov/tei/269/report.pdf), table 2 (scan partly unreadable; only the two limits above are used).
8. Shale Hills observatory, [GSA abstract 232353](https://gsa.confex.com/gsa/2013AM/webprogram/Paper232353.html).

9. Granger 1953, USGS Circular 296, [pdf](https://pubs.usgs.gov/circ/1953/0296/report.pdf), p. 2.

Not opened: Crittenden 1965 (GQ-379, GQ-380: the web file holds the envelope only), Rigo 1968, Granger and others 1952.
