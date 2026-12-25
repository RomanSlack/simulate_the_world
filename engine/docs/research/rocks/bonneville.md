# Lake Bonneville benches and gravel at the foot of the Wasatch

Lane `rock-bonneville`, 2026-12-25. Form: `layers/geology/src/forms/bonneville.rs`.
**M** measured or reported by the source, **D** derived here, **E** estimate.

## Does the lidar already carry the benches?

**Yes, at the foot of Mount Olympus.** In the USGS 1 m lidar behind the terrain pages the ground falls 25 to 33 degrees above and below the Bonneville level, and 6 to 16 degrees across it (5 m height bands at 1565 to 1590 m NAVD88). The Provo bench falls 1 to 4 degrees at 1455 to 1480 m. So **do not add relief inside the lidar pages**. What is missing there is material: rounded lake gravel in cuts, on outer edges and on risers.

Two limits. This was read from the source tiles, not from the engine pages. And the Provo bench below Olympus is built over: the un-humaned pages (`v4n`) cover only 2 km around the Valley View standpoint, so graded lots remain elsewhere.

## Datum

Engine heights are WGS84 ellipsoidal; every source below gives NAVD88 (or older sea-level feet). **Ellipsoidal = NAVD88 - 17.1 m** at the Olympus foot (D: GEOID12B N = -16.45 m from the NGS grid, and -0.70 m from NAD83(2011) to ITRF2014 at 2020.0, EPSG:6319 to 7912). -17.8 m in mid valley, -17.9 m at the lake shore.

## Heights, after rebound

| Shoreline | NAVD88 (m) | Ellipsoidal (m) | Mark, source |
|---|---|---|---|
| Bonneville | 1573 to 1595 | 1556 to 1578 | M, Sugar House quadrangle [1] table 1 |
| Provo | 1466 to 1478 | 1449 to 1461 | M [1] table 1 (its text rounds to 1480) |
| lower, regressive | 1341 to 1463 | 1324 to 1446 | M [1] |
| Stansbury | 1365 to 1372 | 1348 to 1355 | M [1] |
| Gilbert | 1295 to 1297 | 1277 to 1279 (mid valley offset) | M for the basin [2]; not present in the quadrangle [1]. [2] finds older mapping near 1305 m unsupported |

The form uses the Olympus offset for Gilbert too, so it puts that level 0.7 m too high in mid valley.

## Shape of the step

Lidar rows are D: 230 fall lines 20 m apart, 5.5 km of front (UTM 12N 4494500 to 4500000 N), surface smoothed with sigma 2 m. A bench is the longest run between 1555 and 1603 m that falls less than 0.6 times the slope above it. The table keeps the 108 lines with a bench on fronts steeper than 25 degrees; 12 more such lines have none.

| Quantity | 5 / 16 / 25 / 50 / 75 / 84 / 95 % | Mark |
|---|---|---|
| Bonneville bench width (m) | 11 / 31 / 54 / **100** / 173 / 228 / 253 | D |
| Back edge (m NAVD88) | 1563 / 1571 / 1576 / **1582** / 1586 / 1588 / 1600 | D, agrees with [1] |
| Fall across the bench (m) | 1.7 / 4.8 / 7.1 / **13.2** / 19.9 / 24.4 / 32.1 | D |
| Mean slope of the bench (deg) | 3.2 / 4.9 / 5.5 / **7.9** / 9.9 / 12 / 15 | D |
| Slope over 15 m above the back edge (deg) | 15 / 20 / 23 / **28** / 33 / 33 / 37 | D |
| Slope over 15 m below the outer edge (deg) | 4.5 / 8 / 9 / **19** / 27 / 29 / 35 | D |
| Provo bench width (m) | 22 / 28 / 33 / **56** / 104 / 153 / 347 | D, on built ground: rough |
| Provo bench slope (deg) | 0.7 / 1.4 / 3 / **3.7** / 6 / 9 / 15 | D, same |

- In 31 of the 108 lines the bench ran to the 1555 m limit of the search, so the low end of the slope below the bench is partly an artefact. The 77 others give 23 degrees (median) and the form leans that way.
- Other places, M [3]: erosion-dominated benches 25 to 75 m wide, mixed 125 to 200 m, deposition-dominated 300 to 900 m; cut scarps about 35 degrees on the Wasatch front north of Point of the Mountain.
- Olympus itself: a high-energy shore, "mostly a thin mantle of coarse-grained gravel overlying bedrock" (M [4]).
- Exposed thickness: Bonneville gravel under 25 m, Provo gravel under 20 m, Provo delta under 35 m, Bonneville delta under 40 m (M [1]).
- Stansbury and Gilbert widths and slopes in the code: E. Height of the notch face as such: not found; the form uses 15 m of steepened slope (E).

## Gravel

| Quantity | Value | Mark, source |
|---|---|---|
| Size | pebble to cobble gravel in sand; boulders near bedrock | M [1] |
| Median by weight, beach | 204 and 105 mm | D from M [5] table 8 |
| Median by weight, bar | 90 and 77 mm | D from [5] table 8 |
| Median by weight, delta | 217 and 174 mm | D from [5] table 8 |
| Provo gravel | 16 samples, medians from about 5 mm to over 0.5 m | M [5] table 10; seven used, setting of each is E |
| Roundness | subrounded to rounded; angular where bedrock is near | M [1] |
| Older gravel, Utah Valley | mostly subrounded to subangular, a few well rounded | M [5] |
| Shape, one bar | 80 % discs, thickness : width : length 1 : 3 : 5 | M [5] |
| Class shares (8 / 44 / 40 / 8 % subangular to well rounded) | in the code | E |
| Limits of the roundness classes (0.25, 0.35, 0.49, 0.70 Wadell) | in the test | from memory, Powers 1953 not opened |

[5] is southern Utah Valley, 50 km south; no screen analysis was found for the Salt Lake Valley. Its totals reach 100 % without sand, so the matrix is not in them.

**Rock kinds.** Big Cottonwood: mainly white to tan quartzite and quartz monzonite (M [4]). Quartzite of the Big Cottonwood Formation is about 80 % of the clasts at Bear Canyon (M [3]). Bingham soil gravel is dominantly quartzite (M [6]). Shares per source in the code: E.

**Layers.** Provo delta at Big Cottonwood: thick gravel and sand topsets over northwest-dipping sandy foresets, dipping up to 25 degrees (M [4]). Silt foresets reach 27 degrees and a gravel bar 10 degrees in Utah Valley (M [5]). Topset thickness 3 to 8 m, layer thickness 0.25 m, sand shares: E.

## Lime and tufa

- Lime coats clasts from 0.46 m down in Bingham soil; below 0.69 m it is strongly calcareous, very gravelly sand (M [6]). So white undersides belong in cuts, not on the ground. Coated share: E.
- Delta gravel is locally weakly cemented with lime (M [1]).
- Tufa: Provo level, outer edge of the bench, 1 m above to 10 m below it, greyish white, porous, commonly 0.2 to 0.5 m thick (M [7]). Nearest reported sites: north end of the Oquirrh Mountains and Point of the Mountain. **None is reported near Olympus**, so the code allows 5 % on bare rock only (E) and none on gravel.

## Soil, plants, colour

Shares are of lidar cells below Olympus between 4494500 and 4500000 N (D from the soil survey raster).

| Band (m NAVD88) | Soil units | Surface colour, dry / moist | Stones in the top layer |
|---|---|---|---|
| Bonneville 1565 to 1595 | 44 % Henefer-Harkers, 30 % stony terrace escarpments, 10 % Hades-Agassiz, 8 % Wallsburg | 10YR 4/2 and 3/2 / 2/2 | 12 to 35 % by volume |
| 1490 to 1560 | 35 % stony terrace escarpments, 24 % Wasatch loamy coarse sand, 18 % Knutsen-Preston | 10YR 4/2 to 5/2 / 3/2 | 0 to 27 % |
| Provo 1455 to 1480 | 44 % Preston sand, 25 % Bingham gravelly loam | 10YR 4/2 / 3/2 | 0 and 20 % |

- Linear Rec.709: 10YR 4/2 is 0.156 / 0.110 / 0.070, 3/2 is 0.089 / 0.059 / 0.036, 2/2 is 0.045 / 0.028 / 0.015 (`$STW_DATA/raw/soils/colours.jsonl`). A fresh cut (10YR 6/3) is 0.388 / 0.278 / 0.169, 2.5 times the surface.
- Clast colours: `measured-optics.md`. Wet over dry for clasts, 0.65: E.
- Native plants, M [6]: bluebunch wheatgrass, big sagebrush and rubber rabbitbrush on Bingham; the same with needle-and-thread, Indian ricegrass, sand dropseed and oakbrush on gravelly Kilburn terraces; oakbrush on Hillfield, Parleys and Timpanogos too.

**So the benches are dark, grassy ground with scattered stones, not pale gravel beaches.** Pale gravel shows only where the soil is cut.

## Wiring (for `col-rocks`)

1. `layers/geology/src/lib.rs`: `pub mod forms { pub mod bonneville; }` (add to the block the other rock forms use).
2. Pebbles: `Pebble::radius(dir)` on an icosphere gives new worn archetypes for `terrain-micro/src/block_shape.rs`. Its 24 `ROUNDED` kinds are planed glacial granite. Flip `dir` through the half axes, seat the short axis (index 2) upright.
3. Material inside lidar pages: `shore_at(z_ellipsoidal, cell, seed, front, source)`, `cell` = metres along the shore / 250. Use `level`, `part` and `mix`; ignore `slope`, and never call `Step::height` there.
4. Cuts and gullies: `bed(delta, x, z, seed)`, `CUT_MATRIX`, `lime_coat(depth)`.
5. Far views: `Mix::mean(wet)`.

Known gap: `shore_at` draws the back edge at random inside the reported range per 250 m cell, so inside lidar it can miss the real edge by up to about 20 m of height. Better there: find the back edge in the terrain and pass `t` to `mix` directly.

## Sources

1. McKean 2020, Geologic map of the Sugar House quadrangle, [UGS M-285DM](https://ugspub.nr.utah.gov/publications/maps/m-285/m-285.pdf).
2. Oviatt 2014, The Gilbert episode, [UGS MP 14-3](https://ugspub.nr.utah.gov/publications/misc_pubs/mp14-03.pdf).
3. Schofield and others 2004, [Earth Surf. Process. Landforms 29, 1675](https://www.surfacegeology.earth.utah.edu/publications/Schofield_etal_ESPL_2004.pdf).
4. Scott, Shroba and McCoy 1982, field guide, [USGS OFR 82-845](https://pubs.usgs.gov/of/1982/0845/report.pdf).
5. Bissell 1963, Geology of southern Utah Valley, [USGS PP 257-B](https://pubs.usgs.gov/pp/0257b/report.pdf).
6. NRCS series descriptions: [Bingham](https://soilseries.sc.egov.usda.gov/OSD_Docs/B/BINGHAM.html), [Kilburn](https://soilseries.sc.egov.usda.gov/OSD_Docs/K/KILBURN.html), [Hillfield](https://soilseries.sc.egov.usda.gov/OSD_Docs/H/HILLFIELD.html), [Parleys](https://soilseries.sc.egov.usda.gov/OSD_Docs/P/PARLEYS.html), [Timpanogos](https://soilseries.sc.egov.usda.gov/OSD_Docs/T/TIMPANOGOS.html); unit names from [Soil Data Access](https://sdmdataaccess.sc.egov.usda.gov/).
7. Felton and others 2006, [Tufa in Lake Bonneville](https://community.middlebury.edu/~wamidon/pdfs/felton_tufa.pdf).

Not read: Chen and Maloof 2017 (178 GPS heights of the high shoreline). Their data site answered with a browser check.
