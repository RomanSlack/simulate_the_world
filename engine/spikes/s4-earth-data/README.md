# Spike S4: Earth data round trip (Copernicus GLO-30 + Utah lidar)

Task: [tasks/spikes/s4-earth-data-roundtrip.md](../../tasks/spikes/s4-earth-data-roundtrip.md). Run 2026-12-10 by claude-agent-s4.

**Question:** can we fetch one Copernicus GLO-30 tile and one high-resolution Salt Lake Valley lidar tile, put both into WGS84 ellipsoidal heights, and show that they agree where they overlap?

**Answer:** yes, the round trip works and the datum chain is verified. After correct handling, Copernicus sits **+1.05 m (median) above the lidar on open valley ground, with NMAD 1.23 m**. In the steep Wasatch, open-ground NMAD is 3.2 m and RMSE 17 m. Getting the datums wrong in the most common way (converting only one side to ellipsoidal heights) costs **16 m**. Subtler mistakes (treating NAD83 as WGS84, or the wrong US geoid) cost 0.02 to 1.35 m. That is invisible against Copernicus noise but 10 to 30 times the lidar's own accuracy.

## Data (all open, no login)

| Dataset | What we fetched | Datum (verified from) | Size |
|---|---|---|---|
| Copernicus GLO-30 DSM | Tile N40 W112 (1x1 deg: valley, Wasatch, Oquirrhs, lake), AWS `copernicus-dem-30m`, plus FLM/EDM masks and XML | WGS84-G1150, EGM2008 heights (tile XML). The GeoTIFF only says EPSG:4326; `AREA_OR_POINT=Point` | 38.2 MB |
| USGS 3DEP 1 m DEM, `UT_StatewideNCentral_2020_A20` | Tile x43y450 (UTM 12N E 430-440 km, N 4490-4500 km), mountain side: Big and Little Cottonwood canyons, collected Apr-Aug 2020, QL1 | NAD83(2011) UTM 12N, NAVD88 via **GEOID12B** (DEM report `COMPD_CS`, AGRC 2020 QL1 final report) | 182 MB |
| USGS 3DEP 1 m DEM, `UT_2023SaltLakeCo_C24` | Same tile, valley floor (Cottonwood Heights, Sandy), collected Oct-Nov 2023 | NAD83(2011) UTM 12N, NAVD88 via **GEOID18** (vendor XML `altdatum`) | 131 MB |
| ESA WorldCover 2021 v200 (CC BY 4.0) | Window over the tile only, via HTTP range reads | WGS84 | 0.3 MB |
| PROJ grids | `us_nga_egm08_25`, `us_noaa_g2012bu0`, `us_noaa_g2018u0` from cdn.proj.org | | 114 MB |

UGRC's 0.5 m products were not used. The USGS 1 m tiles are derived from the same QL1 collections, so 0.5 m costs below are scaled from 1 m, not measured.

Tile x43y450 needed **two** lidar projects: the 2020 project covers 57% of it (mountains) and the 2023 county project covers 45% (valley floor). They overlap in a 2.4 km^2 strip.

## How to rerun

```bash
python3 -m venv /data/stw/.venv
/data/stw/.venv/bin/pip install rasterio pyproj numpy scipy matplotlib requests
cd spikes/s4-earth-data
/data/stw/.venv/bin/python -I fetch.py        # ~470 MB into $STW_DATA/raw and $STW_DATA/proj, skips files already present
/data/stw/.venv/bin/python -I global_size.py  # lists the Copernicus bucket (resumable .jsonl), ~1 min
/data/stw/.venv/bin/python -I analyze.py      # comparisons -> results.json, 2.5 to 3.5 min, 5.3 GB peak RAM (measured)
/data/stw/.venv/bin/python -I encode.py       # disk cost -> disk_results.json, ~1 min, ~1.5 GB of test encodings
/data/stw/.venv/bin/python -I figures.py      # hillshades here, plots in $STW_DATA/spikes/s4/fig and gallery/2026-12-10
```

Versions: rasterio 1.5.2 (GDAL 3.12.2), pyproj 3.8.0 (PROJ 9.8.1). `$STW_DATA` defaults to `/data/stw`. Total on disk for this spike: ~2.4 GB (raw 0.34 GB, grids 0.11 GB, outputs 1.9 GB, mostly test encodings that can be deleted).

## Method

1. Copernicus: `h = H_EGM2008 + N_EGM2008`. Pixel centres sit at whole arc-seconds (pixel-is-point).
2. Each Copernicus centre is mapped into the lidar frame with the **time-dependent Helmert ITRF2014 to NAD83(2011)** at epoch 2013.5 (mid TanDEM-X), then into UTM 12N.
3. The lidar is averaged over the Copernicus cell footprint (23.5 x 30.8 m box filter at 1 m, bilinear between posts). Then `h = H_NAVD88 + N_geoid` (GEOID12B or GEOID18 per project), and Helmert to ITRF2014.
4. Difference = Copernicus minus lidar. "Open ground" means all 3x3 WorldCover 10 m cells around the centre are shrub, grass or bare. This mask exists because Copernicus is a surface model.
5. Naive variants are the same pipeline with one mistake each.
6. Horizontal check: shift the lidar sampling point over a +/-30 m grid (2 m steps, then 0.25 m) and minimise the NMAD of the difference on open ground steeper than 10 degrees.

PROJ runs with network off and `only_best=True`, so a missing grid is an error rather than a silent "ballpark" transform (see findings).

## Results

### Transformation sizes at this site

| Term | Value |
|---|---|
| EGM2008 undulation N | -16.80 to -15.80 m |
| GEOID18 minus GEOID12B | +2.4 cm (p05-p95: 1.2 to 3.7 cm) |
| NAD83(2011) to ITRF2014 @2013.5, horizontal | 1.35 m (1.24 m E, 0.53 m N in UTM) |
| NAD83(2011) to ITRF2014 @2013.5, vertical | -0.71 m |

### Copernicus minus lidar, open ground (m)

Valley floor (2023 lidar, n = 12,468 Copernicus pixels):

| Handling | mean | median | RMSE | NMAD | p95 abs |
|---|---|---|---|---|---|
| **correct** | 1.44 | **1.05** | 5.69 | **1.23** | 6.48 |
| raw values (EGM2008 vs NAVD88, NAD83 = WGS84) | 0.87 | 0.50 | 5.66 | 1.42 | 6.68 |
| only Copernicus converted to ellipsoidal | -15.58 | -15.95 | 16.55 | 1.48 | 19.02 |
| both geoids applied, NAD83(2011) = WGS84 | 0.85 | 0.49 | 5.66 | 1.40 | 6.69 |
| wrong geoid (GEOID12B instead of 18) | 1.46 | 1.07 | 5.69 | 1.23 | 6.47 |
| Copernicus read as pixel-is-area (half-pixel shift) | 2.68 | 1.07 | 8.12 | 4.19 | 15.50 |

Mountains (2020 lidar, n = 16,092, 91% of them on slopes over 30 degrees):

| Handling | mean | median | RMSE | NMAD | p95 abs |
|---|---|---|---|---|---|
| **correct** | 3.32 | **1.39** | 16.87 | **3.16** | 39.27 |
| raw values | 2.53 | 0.67 | 16.93 | 3.48 | 39.43 |
| only Copernicus converted | -13.59 | -15.46 | 21.56 | 3.44 | 41.27 |
| NAD83(2011) = WGS84 | 2.47 | 0.62 | 16.92 | 3.48 | 39.39 |
| wrong geoid (GEOID18 instead of 12B) | 3.29 | 1.36 | 16.86 | 3.16 | 39.25 |
| pixel-is-area | 8.22 | 9.40 | 17.34 | 10.13 | 33.90 |

By slope, valley open ground (correct handling): 0-5 deg median +0.75, NMAD 1.14 m (n 2,711). Over 30 deg: median +1.39, NMAD 1.59, p95 abs 12.2 m.

All pixels, no mask (shows the DSM effect), by WorldCover majority class, correct handling:
- Valley: tree +3.11, built +2.22, shrub +1.35, grass +1.04 (medians, m).
- Mountains: tree +4.27 (n 55,922, RMSE 10.0).
- Pixels off by more than 15 m: 0.9% in the valley, **10.8% in the mountains**.

### Horizontal alignment

| | Valley (2023) | Mountains (2020) |
|---|---|---|
| Best lidar shift, correct handling (E, N) | +1.75, +0.50 m | +2.50, +0.75 m |
| NMAD at zero shift, then at best shift | 1.22, then 1.13 m | 3.17, then 2.68 m |
| Best shift with NAD83 = WGS84 | +3.00, 0.00 (moved +1.25, -0.50; predicted +1.24, -0.53) | +3.75, +0.25 (moved +1.25, -0.50) |
| Best shift with pixel-is-area | -9.75, +16.00 (moved -11.5, +15.5; predicted -11.8, +15.4) | -9.00, +16.25 |

The search recovers both injected errors to within its 0.25 m step, so the method resolves sub-metre shifts. What remains after correct handling (about 2 m, mostly east) is Copernicus's own geolocation offset, and it is consistent between the two sites.

### Lidar vs lidar (2020 vs 2023 overlap, 1 m posts, 2.44 M px)

| Surface | NAVD88 values as-is, median (NMAD) | Ellipsoidal with each project's geoid, median (NMAD) |
|---|---|---|
| Flat built-up (mostly pavement), n 3,643 | -0.142 m (0.022) | **-0.111 m (0.028)** |
| Any surface under 10 deg slope, n 76,869 | -0.149 m (0.062) | -0.118 m (0.063) |
| Whole overlap | -0.157 m (0.163) | -0.129 m (0.163) |

The 2023 surface is about **11 cm lower** than the 2020 surface on pavement, even after each project's geoid is applied correctly. The geoid correction itself is real (+3 cm here, as predicted). Both projects claim 5 to 10 cm RMSEz. The cause is unknown.

### Disk cost

Measured on the full Copernicus tile (9,413 km^2, 1,377 posts/km^2 at 40.6 N) and on a merged 1 m lidar tile (100 km^2, 2023 data where present, else 2020, no gaps):

| Encoding | Copernicus 30 m: B/km^2 (bits/post) | Lidar 1 m: MB/km^2 (bits/post) |
|---|---|---|
| float32 raw | 5,507 (32) | 4.00 (32) |
| as downloaded (COG deflate with overviews / 3DEP LZW, no predictor) | 4,059 | 2.9 to 3.2 per covered km^2 |
| float32 deflate + float predictor | 2,978 (17.3) | 1.74 (13.9) |
| float32 zstd + float predictor | 2,931 (17.0) | 1.69 (13.6) |
| LERC + zstd, max error 1 cm | 2,010 (11.7) | 1.06 (8.4) |
| LERC + zstd, max error 10 cm | 1,457 (8.5) | 0.51 (4.1) |

Extrapolation. The Salt Lake Valley is taken as **1,300 km^2**: valley floor plus benches and foothills up to about the canyon mouths, not the full Wasatch and Oquirrh ranges.

| Scope | zstd float | LERC 1 cm | LERC 10 cm | raw float32 |
|---|---|---|---|---|
| SLV at 30 m | 3.8 MB | 2.6 MB | 1.9 MB | 7.2 MB |
| SLV at 1 m | 2.2 GB | 1.4 GB | 0.67 GB | 5.2 GB |
| SLV at 0.5 m (4x posts, same bits/post: an upper bound) | 8.8 GB | 5.5 GB | 2.7 GB | 20.8 GB |
| Global land (148.9 M km^2) at 30 m, our density | 436 GB | 299 GB | 217 GB | 820 GB |
| **Global GLO-30 actually on AWS (measured)** | 26,450 tiles, **589 GB** DEM layer (1,384 GB with aux layers) | | | |
| Global land at 1 m (for scale) | 252 TB | 157 TB | 76 TB | 596 TB |

Our 40 deg N tile overstates the global average post density, because GLO-30 widens longitude spacing above 50 deg. The real compressed global number is in the 217 to 589 GB range depending on encoding.

## Findings worth keeping

1. **Agreement with Copernicus cannot validate datum handling.** The "raw values" mistake gives a median of +0.50 m against +1.05 m for correct handling, so it *looks* better. The roughly 0.75 m vertical datum terms are swamped by Copernicus's own +1 m bias and 1.2 to 3 m noise. Datum code must be tested against geodetic control (NGS datasheets or NCAT), not against another DEM.
2. **File headers under-specify the datum.** 3DEP 1 m GeoTIFFs say only "NAD83 / UTM zone 12N" (EPSG:26912): no realization, no vertical CRS. The per-tile XML says NAVD88 but not which geoid. The geoid is only in project reports (GEOID12B for 2020, GEOID18 for 2023 on the *same* tile). Copernicus says EPSG:4326 with no vertical CRS.
3. **PROJ silently degrades.** Without the grids it returns "ballpark" vertical transforms (an identity, accuracy -1). `EPSG:6319 -> EPSG:4979` (generic WGS 84) picks "NAD83(2011) to WGS 84 (1)", a null transform with 2 m stated accuracy. To get the 1.35 m / 0.71 m Helmert you must target ITRF2014 or WGS 84 (G2139) explicitly, and pass an epoch. PROJ's default for EPSG:26912 to EPSG:4326 (what the 3DEP header implies) is also a null transform ("NAD83 to WGS 84 (1)", 4 m stated accuracy). Checked in pyproj. `gdalwarp` uses the same PROJ logic but was not run.
4. **Copernicus quality in steep terrain is poor and unflagged.** 10.8% of mountain pixels are off by more than 15 m. One 0.85 km^2 patch in Big Cottonwood Canyon is +42 m (median), and the filling mask marks it as original TanDEM-X data (FLM 2, EDM 1). Code meanings were inferred from tile counts; check them against the product handbook. Likely layover or phase unwrapping, UNVERIFIED.
5. **The datasets are a decade apart, and people dig.** A terraced pit near the Big Cottonwood mouth (-111.789, 40.622; benches visible in the lidar hillshade) is up to 78 m lower in the 2023 lidar than in Copernicus. Choosing a source epoch is part of un-humaning.
6. **Lidar collections disagree with each other by about 11 cm** after correct datum handling. Seams between collections need bias estimation on stable surfaces.
7. **Global 30 m does not fit the Phase 1 disk budget.** 589 GB as distributed, at least 217 GB re-encoded, against 150 GB budgeted and 179 GB free on `/data`.

## Images

- `hillshade_copernicus_N40W112.png`: whole Copernicus tile, 560 px.
- `hillshade_lidar_x43y450.png`: merged 1 m lidar tile at 4 m, 560 px.
- Gallery copies plus the zoom, difference map, datum histograms and alignment plot are in `gallery/2026-12-10/20-s4-*.png` to `25-s4-*.png`.
