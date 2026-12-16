# Layer: Data pipeline (`data-pipeline`)

> Location note: per [ARCHITECTURE.md section 10](../docs/ARCHITECTURE.md) and [LAYERS.md](../LAYERS.md), the data pipeline is an offline Python tool, not a runtime layer, so its spec and code live in `pipeline/` rather than `layers/data-pipeline/`. The task file `data-pipeline-0001` says `layers/data-pipeline/README.md`; ARCHITECTURE.md wins. Template: [layers/_TEMPLATE.md](../layers/_TEMPLATE.md).

**Maturity:** M1 (Specced)
**Bands:** B0-B3 (data exists down to the 0.5 m lidar limit, which `terrain` reaches at about 120 m camera distance, the B3/B4 boundary)
**Depends on:** `planet-shape` (cube-sphere mapping, cell metrics and areas, EGM2008 grid), `procgen-core` (`CellKey`, face-edge canonicalization), `core-coords` (world frame: ITRF2020 at epoch 2020.0, proposed)
**Depended on by:** `terrain` (height pages, roughness classes), `streaming` (page files and manifest), `ocean` and `water-lakes` (bathymetry, lake level), `ecology`, `soil`, `geology` (class rasters, later), `atmosphere` (later: aerosol climatology), `bench` (build manifests make results reproducible; held-out lidar checkpoints), `world-state` (build id that events are recorded against)

## Purpose

The pipeline turns **measured Earth** into **engine pages**: it fetches open datasets, records exactly what they are (version, checksum, license, datum), puts them into one geodetic frame, blends them, removes human landforms, derives the fields other layers need, and writes content-addressed, cell-aligned pages plus a build manifest. It runs offline (a batch or background job), never at frame time, and is deterministic: the same catalog, code version and parameters give bit-identical pages.

It is **not** responsible for: anything below data resolution (`terrain`'s procedural refinement, `terrain-micro`), paging pages into memory at runtime (`streaming`), the ellipsoid, geoid and cube mapping math (`planet-shape`; the pipeline calls the same functions or a tested Python port), key topology (`procgen-core`), or deciding which plant grows where (`ecology`; the pipeline only supplies BpS, soil and climate rasters).

## What reality looks like (what the data is, measured)

All numbers from [spike S4](../spikes/s4-earth-data/README.md) unless marked; S4 ran on Copernicus tile N40 W112 and 3DEP 1 m tile x43y450 (Big and Little Cottonwood mouths).

**Sizes.**

| Dataset | Measured size | Source of the number |
|---|---|---|
| Copernicus GLO-30, global | 26,450 tiles, 589 GB DEM layer as distributed (1,384 GB with auxiliary layers) | S4, AWS bucket listing |
| Copernicus GLO-90, global | 26,475 tiles, **71.1 GB** DEM layer (185 GB with auxiliary layers) | this spec, `pipeline/studies/glo90_size.py` (listing of `copernicus-dem-90m`, 2026-12-10) |
| Copernicus 30 m, re-encoded | 2,931 B/km^2 zstd float, 2,010 (LERC 1 cm), 1,457 (LERC 10 cm) | S4, one tile at 40.6 N |
| Lidar 1 m, re-encoded | 1.69 MB/km^2 zstd float, 1.06 (LERC 1 cm), 0.51 (LERC 10 cm) | S4 |
| Salt Lake Valley (1,300 km^2) | 1.4 GB at 1 m, about 5.5 GB at 0.5 m (LERC 1 cm; 0.5 m is an upper bound scaled from 1 m) | S4 |

**Accuracy and datums.**

- Copernicus minus lidar, open ground, correct datum chain: valley median +1.05 m, NMAD 1.23 m; mountains median +1.39 m, NMAD 3.16 m, RMSE 16.9 m, 10.8% of pixels off by more than 15 m. A 0.85 km^2 patch in Big Cottonwood Canyon is +42 m and is flagged as original TanDEM-X data.
- Copernicus geolocation vs lidar: about 2 m (+1.75 E, +0.5 N valley; +2.5, +0.75 mountains), consistent between sites.
- Lidar vs lidar (2020 QL1 vs 2023 Salt Lake County, overlap 2.4 km^2): 11 cm step on flat pavement (NMAD 2.8 cm) after each project's geoid is applied.
- Datum terms at the site: EGM2008 N = -16.8 to -15.8 m; GEOID18 minus GEOID12B = +2.4 cm; NAD83(2011) to ITRF2014 at 2013.5 = 1.35 m horizontal, -0.71 m vertical. Cost of single mistakes: one side left orthometric -16 m; NAD83 = WGS84 1.35 m horizontal; Copernicus read as pixel-is-area about 19 m horizontal.
- **File headers lie by omission.** 3DEP GeoTIFFs say only EPSG:26912 (no realization, no vertical datum); the geoid appears only in project reports (GEOID12B for 2020, GEOID18 for 2023 on the *same* tile). PROJ silently returns null "ballpark" transforms unless the network is off, `only_best=True`, and the target frame and epoch are explicit.
- **Agreement with Copernicus cannot validate the datum chain**: the naive raw-value comparison gives median +0.50 m against +1.05 m for the correct chain, so it looks better. Datum code is tested by known-offset injection and geodetic control only.

**Roughness** ([research 05](../docs/research/05-wasatch-roughness-spectrum.md), terrain-0007, measured on 0.5 m lidar, natural land cover only):

- Steep and alpine terrain: one power law from 1 m to 256 m, PSD slope beta = 3.9 to 4.2 (H about 1); median slope 35 to 36 deg at every resolution from 0.5 to 32 m, 90th percentile rising 6 to 7 deg from 32 m to 1 m.
- Fans, foothills and valley floor flatten below 4 m (fan beta 3.09 at 1-4 m vs 4.04 at 4-32 m); valley floor at 1-4 m is at the lidar noise level (1 cm RMS per octave).
- A 1 m product of the same collection carries 30% less 2-4 m amplitude than the 0.5 m product.

**Human landforms** ([research 03 section 4](../docs/research/03-earth-data-salt-lake-valley.md), quarry spike `data-pipeline-0009`):

- Bingham Canyon pit about 4 km wide and 1.2 km deep; tailings, gravel pits, freeways, causeways, evaporation ponds survive bare-earth lidar.
- The gravel pit at the Big Cottonwood mouth (433.3 km E, 4,497.1 km N, UTM 12N) is up to **82 m lower today than in the 2013 lidar** and 76.5 m lower than Copernicus (2011-2015, 10 m grid comparison); 32 ha of a 1.2 km box moved more than 1.5 m in ten years. The 2013 surface already contains an older pit complex, so no available DEM shows natural ground there. Reconstruction results: see Un-humaning track.

## Representation per scale band

What the pipeline produces for each band, and how adjacent sources meet. Levels are `CellKey` cell levels (`procgen-core`); local cell sizes at the Salt Lake Valley from the terrain spec (level 24 = 0.51 x 0.53 m at Twin Peaks; each level up doubles it).

| Band | Data levels (sample cells) | Source | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | pyramid levels up to about 13, area-weighted means of finer pages | GLO-90 land, GEBCO 2026 ocean (15 arc-seconds, about 460 m) | Pyramid: every coarser sample is the area-weighted mean of its four children, so B0 is consistent with B1 by construction |
| B1 (200 to 10 km) | GLO-90 sampled at level 17 (about 70 m); 3DEP 10 m in the US where a region needs it | GLO-90 everywhere (stored locally); GLO-30 per region on demand | When GLO-30 is ingested for a region, the GLO-90-derived pages over it are **rebuilt from the GLO-30 pages** (area-weighted), and the rebuild is a new page version. Otherwise the coarse levels would disagree with the fine ones and terrain would pop. A feathered border of 16 samples blends GLO-30 into GLO-90 outside the region, after bias removal (Fuse) |
| B2 (10 to 1 km) | GLO-30 at level 19 (about 17 m) per region; lidar 1 m at level 23 (about 1.05 m) in showcase regions | GLO-30 regional cache; 3DEP 1 m | Same pyramid and feathering rule at the lidar boundary; Copernicus is shifted and bias-corrected to the lidar first (S4: about 2 m and +1 m; `data-pipeline-0006` in ITRF2020 @ 2020.0: 1.23 m and 0.97 m) |
| B3 (1 km to 100 m) | lidar 0.5 m at level 24 (showcase regions, `research` profile until the UGRC license is verified) | UGRC 0.5 m | Below the finest data level `terrain` refines procedurally, using the pipeline's roughness class page and the per-class amplitude table (Derive). Where cells were reconstructed by un-humaning, the provenance page says so |

**Sample level rule:** a source is sampled at the coarsest level whose local mean cell edge is at most 1.1 x the source post spacing (no loss of resolution, at most about 2x oversampling per axis). Applied in `data-pipeline-0004` (`pipeline/tile/s4.py`): 1 m lidar at level 23 (1.03 m cells at Twin Peaks); GLO-30 at **level 18** (32.6 m cells against 30.9 m posts), not the 19 in the table above, which would oversample 4x; GLO-90 at level 17 globally (66 m at Twin Peaks; GLO-90 posts are 92.6 m north-south).

## Stages (normative)

The ARCHITECTURE.md section 8 pipeline, with what S4 and the 2026-12-10 studies taught us.

1. **Catalog.** One STAC item per source file or collection, JSON in git under `pipeline/catalog/`, data under `$STW_DATA/raw`. Fields: `url`, `sha256`, `bytes`, `license_class` (`pd`, `cc0`, `cc-by`, `nc`, `sa`, `unverified`), attribution string, `collected` (date range), `published`, product type (`dsm` or `dtm`, hydro-flattened or not), and a **datum record**: horizontal frame and realization (e.g. NAD83(2011)), coordinate epoch if any, vertical datum, geoid model, pixel-is-point or pixel-is-area, and the document each field was read from (project report URL). A missing datum field is a build error.
2. **Ingest.** AOI-windowed HTTP range reads (GDAL `/vsicurl/`, as S4 did for WorldCover and the 2026-12-10 studies did for the UGRC 0.5 m VRT and NED). Each file or window is written to `<name>.part`, renamed when complete, and recorded in a manifest immediately; reruns skip what exists. Raw files are immutable. Before a large job, check free space on `/data` and stop below 20 GB.
3. **Normalize.** Into the world frame: ITRF2020 at epoch 2020.0, ellipsoidal heights (the `core-coords` proposal; S4 used ITRF2014 at 2013.5 because it was comparing with TanDEM-X, which is not the build frame). NAD83(2011) coordinates are plate-fixed, so lidar from any year goes through the same time-dependent Helmert to ITRF2020 at 2020.0. Copernicus (WGS84-G1150, about epoch 2013) is propagated to 2020.0 (centimetres, negligible at 30 m, recorded anyway). PROJ runs with network off and `only_best=True`; grids come from the catalog. Nodata, units and pixel convention are resolved here. Implemented in `pipeline/normalize/` (`data-pipeline-0003`): NAD83(2011) goes through EPSG "ITRF2020 to NAD83(2011) (1)" (14 parameters, t0 2010.0) evaluated at 2020.0; the Copernicus WGS84(G1150) to ITRF2020 residual (under about 0.2 m horizontal) is recorded, not applied. The 2013 Wasatch lidar's project report says NAVD88 via **GEOID12A**, which PROJ's CDN does not carry; NGS's CONUS GEOID12A and GEOID12B binaries are byte-identical (sha256 06d3a210...), so GEOID12A maps to `us_noaa_g2012bu0.tif`.
4. **Fuse.** Per collection, estimate vertical bias (and for Copernicus, horizontal shift) against the best collection on **stable surfaces** (flat pavement and rooftops are human but they do not move: the right control for bias, never terrain), excluding the epoch-change mask. Then blend with feathered weights (16 samples) where collections overlap. Newest collection wins for terrain shape, except where Un-human chooses an older epoch. Implemented in `pipeline/fuse/` (`data-pipeline-0006`), see "Fuse as built" below.

### Fuse as built (`data-pipeline-0006`)

Run: `python -I pipeline/run.py fuse.lidar`, then `fuse.copernicus` and `tile.s4 fused`; on the pod `pipeline/fuse/pod_run.sh` does all of it, fetching inputs from the providers (`ingest.assets`, sha256-checked against the catalog) because the owner's uplink is about 0.2 MB/s. Quick mode (`--quick`, 2 x 2 km across the seam) runs in about 40 to 60 s locally and is a test.

- **Grid and frame.** The three 1 m collections of tile x43y450 share one NAD83(2011) / UTM 12N grid, so the fuse runs there in NAD83(2011) ellipsoidal heights (each collection's own geoid applied: GEOID12A, 12B, 18). The NAD83(2011) to ITRF2020 Helmert is the same for all three, so steps and biases are frame-independent. The output raster carries an ellipsoidal NAD83(2011) datum record and goes through `normalize` like any source.
- **Anchor:** the newest collection (2023). No better absolute control exists in the tile: one NGS mark with a GPS ellipsoidal height (LO0873, a monument top).
- **Shift.** Each older collection gets a constant horizontal shift from a trimmed regression of the height difference on the surface gradient (slopes 3 to 35 deg). The 2013 collection sits **0.94 m** from the newer two (E +0.46, N -0.81 m to sample it at; phase correlation of curvature on 1,285 windows agrees within 0.12 m; the three pairwise shifts close within 6 cm). 2020 vs 2023: 0.24 m. Cause unknown; not the 0.5/0.5 m signature of a half-pixel error.
- **Bias field, not a constant.** 2023 minus 2020 on pavement is -0.138 m at Big Cottonwood and -0.103 m at Little Cottonwood, 5 km apart; 2023 minus 2013 drifts 6 cm north to south. So the correction is a smooth field: medians of (reference minus collection) on stable ground in 100 m bins, spread by normalized Gaussian convolution (sigma 150 m, weight sqrt(n) per bin), pulled to the collection's global median (prior weight 0.05) where no stable ground is near. Stable ground: valid in both, slope under 10 deg in both, not water, not in the epoch-change mask, within max(4 NMAD, 0.25 m) of the median difference. Resulting fields: 2020 -0.181 to -0.106 m (global -0.122), 2013 -0.117 to +0.004 m (global -0.058).
- **Epoch change:** |difference - bias| > 1.5 m, components of at least 50 samples, dilated 3 samples; excluded from bias estimation and written as `change.tif` (bit 0: 2013 vs newer, bit 1: 2020 vs 2023) with a version id (`x43y450-epoch-change-<sha256 prefix>`) recorded in the build manifest for the un-human stage. 2013 vs newer: **112.4 ha**, up to 82.2 m (the gravel pit); 2020 vs 2023: 1.4 ha.
- **Blend:** oldest to newest, each newer collection composited with weight min(1, d / 16), d its distance in samples to its own no-data edge (nothing is extrapolated). On this tile 2013 never wins (2020 and 2023 cover everything): 2020 54.9%, 2023 45.1% of samples. The 2013 correction matters for the un-human splice (method C of the quarry spike).
- **Copernicus GLO-30** against the fused lidar in the world frame (10 m grid, lidar box mean 31 m, open land cover only): `cop(x + u) + b` with u = **(-1.19 E, -0.31 N) m**, b = **-0.97 m** (the lidar is 0.97 m below Copernicus on flat open ground). Same direction as S4 (Copernicus displaced west and south) but 1.2 m instead of S4's 1.8 m; S4 used ITRF2014 at 2013.5 and a 0.25 m grid search on slopes over 10 deg. North/south halves give E -1.27 / -1.12, N -0.06 / -0.46 m, and the bias predicts the other half within 0.11 m. Applied by `tile.sources.Shifted`. **Not done yet:** blending GLO-30 into the lidar pyramid across levels (18 vs 23); the two remain separate builds.
- **Scoring is out of sample:** fields are fitted on one half of a 200 m checkerboard and scored on the other, both ways. `fuse.lidar key=value` runs a parameter variant and appends its metrics to `$STW_DATA/derived/fuse/sweep.jsonl`.
5. **Un-human.** See the track below. Output: modified height samples, a provenance class per sample, and the versioned mask.
6. **Derive.** At data levels: slope, aspect, curvature, flow direction and accumulation, wetness index, roughness class (per [research 05](../docs/research/05-wasatch-roughness-spectrum.md) classes, `data-pipeline-0008`), and class rasters (geology, soil, BpS) as palette ids. Climate and insolation come later.
7. **Tile.** `stw.hpage/1` pages per (layer, `CellKey`), pyramid built bottom-up with area weights from `planet-shape`'s cell areas (they differ by up to 2.087x across a face).
8. **Package.** Content-addressed page blobs (`sha256` of the compressed bytes) in a per-region archive with an index, a build manifest, and a generated `ATTRIBUTION`.

## Un-humaning track

The baseline epoch "Natural Present" (ADR 0004) needs today's terrain without human landforms. This is the hardest part of the pipeline and has its own tasks: `data-pipeline-0007` (mask), `0009` (quarry spike), later Bingham, freeways, lake works, river un-flattening.

**Mask** (versioned, recorded in every build manifest), union of:
- **epoch differencing** between collections (2013, 2020, 2023 on tile x43y450; anything that moved more than 1.5 m in ten years is human here, measured on the quarry);
- **vectors**: NLCD developed and impervious, UGRC roads, rail and canals, USGS USMIN mines; never OpenStreetMap in the `open` profile (ODbL);
- **a geometric detector** for engineered ground (very smooth planes on slopes, benches, sharp cut and fill breaklines).

**Reconstruction** by feature size (research 03 section 4, refined by the quarry spike):
- small features (under about 150 m): mask, biharmonic inpaint from the surrounding natural ring, plus conditional roughness with the measured class spectrum (noise minus its own boundary interpolation, so the boundary does not move); re-cut drainage through former embankments;
- recent excavations: where an older collection predates the change, splice the older surface in (older data as guide); it is still a human surface wherever the older collection already contained the feature;
- large excavations and fills (Bingham, tailings, airport): historical topographic maps (USGS 1:24,000 from 1952 exist for Draper and Sugar House) plus a geomorphic model; a future task.

**What the quarry spike measured** (`data-pipeline-0009`, 58.8 ha mask, `gallery/2026-12-10/150-data-unhuman-*.png`):
- Epoch differencing is the reliable mask signal. The geometric detector is not: it caught 0.1% of the freshly dug area and flags 60% of natural alluvial fan ground (17% foothill, 2% steep).
- Biharmonic inpainting alone: hold-out RMSE 4.5 to 15.4 m (mean 10.4 m) on natural steep ground, roughness at 2-8 m only 21 to 25% of real, and up to 28,700 m^3 of artificial closed depressions. Obviously fake.
- Plus measured roughness (class spectrum, amplitude from the ring) and depression filling: roughness ratio 0.74 to 1.37, no sinks, but slopes 2.7 to 5.4 deg too steep and an isotropic texture that does not look like a hillslope. **A radial spectrum is necessary, not sufficient**: natural slopes have downslope-aligned gullies.
- 2013 splice: best where the older epoch was natural; it brings back pre-2013 human benches where it was not.
- Next: drainage-aware synthesis (stream power plus diffusion) and the 1952 topographic sheets as the large-scale guide.

**Validation without ground truth** (the quarry spike measured each of these):
- **hold-out on natural ground**: copy the real mask shape onto natural slopes of the same class, reconstruct, compare with the real lidar (RMSE, bias, roughness ratio per octave, slope distribution, sinks);
- **older-epoch truth**: reconstruct an area dug between two collections from the newer surroundings only and compare with the older surface;
- **plausibility inside the real mask**: roughness per octave and slope distribution vs a natural ring around it, no closed depressions (sinks) on hillslopes, continuous drainage;
- photos and historical maps in `bench/references/` for human review only.

## Build profiles

- `open` (default, the community build): only `pd`, `cc0`, `cc-by` sources. A build that would read an `nc`, `sa` or `unverified` item fails, with the item named.
- `research`: may add non-commercial or share-alike sources (FABDEM, WorldClim, MERIT Hydro) and not-yet-verified ones (the UGRC 0.5 m lidar today). Its packages carry `profile: research` in the manifest and are never published as the community build.
- License state of today's inputs: Copernicus DEM free with attribution (open); USGS 3DEP and NED public domain (open); ESA WorldCover CC BY 4.0 (open); UGRC 0.5 m not stated on the UGRC page (UNVERIFIED, so `research` only). The 3DEP 1 m product of the same 2013 collection is public domain, so the `open` build can still have the Wasatch at 1 m. NOMAD v2.0 (SeaBASS in situ ocean optics, Werdell and Bailey 2005) is "research use only" (`nc`, so `research` only): it is used for evaluation (`ocean.rrs_vs_nomad`), never as an engine input, and its derived subset stays under `$STW_DATA/refs/ocean/`, out of git (manifest: `bench/refs/public/ocean/nomad_case1.manifest.json`).
- Checked in `data-pipeline-0002` (catalog items in `pipeline/catalog/items/`, `python -I pipeline/run.py catalog --files`): the `eula_F.pdf` in the AWS bucket's `INFO/` folder is the **restricted** GLO-30-R / EEA-10-R licence (non-commercial clauses), not the public one. The public GLO-90-F and GLO-30-F licences are in `cop_dem_licenses_v2.pdf` (sha256 bb4a01dc...): use, reproduction, distribution and adaptation free of charge, with the Art. 6(b) notice and the Art. 6(c) liability disclaimer, both reproduced verbatim in every generated `ATTRIBUTION`. Classed `cc-by` (attribution-only in effect, not literally CC BY). EGM2008 and the NGS geoid grids are classed `pd` by inference (US Government works, 17 U.S.C. 105; no distributor states a licence): a judgement call, flagged in the items.

## Caching and disk

- Every derived artifact is keyed by `sha256(input checksums, stage code version, parameters)`; a rebuild skips cached keys. The raw store is never edited.
- **Global baseline: GLO-90**, 71.1 GB as distributed: that alone exceeds `terrain`'s 60 GB disk budget, so it must be re-encoded into pages. Measured (`data-pipeline-0005`): **28.37 GB** of `stw.hpage/1` pages at 1/8 m (target at most 35 GB). The raw tiles were deleted after the build (the raw budget below is 20 GB and `/data` reached 100% full from other jobs); `listing.jsonl` and `manifest.jsonl` (md5 per tile) stay, and `python -I pipeline/run.py ingest.glo90 download` refetches and verifies them in about 65 minutes.
- **GLO-30 per region on demand**, from the AWS cloud-optimized copy by range reads, as a background job; LRU cache with a 15 GB budget; regions on golden camera paths pinned.
- **Lidar for showcase regions only**: Salt Lake Valley at 1 m about 1.4 GB, at 0.5 m about 5.5 GB.
- Disk plan inside terrain's 60 GB: GLO-90 pages 35 + GLO-30 cache 15 + SLV lidar 6 + derived class pages and headroom 4. Raw downloads are separate and deletable after a build (S4 left 1.9 GB of test encodings; `$STW_DATA` is 6.9 GB today including tools and spike builds, raw data 0.8 GB).

## Inputs

- Remote open datasets (catalogued; see the starter table in ARCHITECTURE.md section 8 and [research 03](../docs/research/03-earth-data-salt-lake-valley.md)).
- `planet-shape`: `key_point`, `cell_metrics` (cell area for pyramid weights), EGM2008 undulation (same grid the engine uses). Python port must agree with the Rust functions within 1 mm on a shared test vector file.
- `procgen-core`: `CellKey`, parent/children, neighbour canonicalization across face edges (for border samples).
- `core-coords`: the world frame definition (ITRF2020, epoch 2020.0, proposed).

## Outputs (contract)

**Page files**, format `stw.hpage/1` (one per layer and `CellKey`):

```text
header (little-endian, 64 bytes):
  magic "STWP", version u16 = 1, layer u16 (1 = height, 2 = roughness class, 3 = provenance, ...)
  key: face u8, level u8, i u32, j u32          // page key P; samples are cells of level P.level + 8
  n u16 = 256, border u16 = 2                  // (n + 2*border)^2 samples, row-major, j outer
  dtype u8 (1 = u16, 2 = u8, 3 = f32), codec u8 (1 = zstd, 2 = Lorenzo + byte planes + zstd, u16 only)
  offset f64, scale f64                        // height layer: h = offset + scale * q, metres, ellipsoidal, world frame
  build_id hash u64, source_mask u32           // which catalog sources contributed (bit k = manifest source k)
  12 reserved zero bytes
payload: zstd-compressed samples (codec 1) or codec 2 body
```

Codec 2 and no data (added by `data-pipeline-0004`, normative; reference code `pipeline/tile/hpage.py`, round-trip tests in `pipeline/tests/test_hpage.py`): residual r = q[j,i] - q[j,i-1] - q[j-1,i] + q[j-1,i-1] (outside the page reads as 0) mod 2^16, zigzag to u16, stored as two byte planes (all high bytes, then all low bytes), then zstd. u16 q = 65535 means **no data** (no source covers the cell), f32 pages use NaN; when a page has no-data samples they are filled from the left neighbour for prediction and a packbits mask (1 = no data, row-major) follows the planes. Measured on GLO-90 (16 rugged Ethiopian pages, scale 1/8 m): codec 1 12 to 15 bits per sample, Lorenzo 8.2, Lorenzo plus byte planes 6.7 (order-0 entropy 6.6); zstd level 19 gains under 1% over level 9 at 10 to 25x the time, so builds use level 9.

- Height samples are **area-weighted cell means** (not point samples) in ellipsoidal metres in the world frame.
- **Quantization (changed from `scale = max(range / 65535, 0.001)`):** one power-of-two `scale` per build and layer, and every page's `offset` is a multiple of it, so all pages share one lattice h = k * scale. A border sample is then bit-identical to the owner page's sample (a per-page scale cannot guarantee that), and steps do not depend on page relief. `scale` is at most a quarter of the source's 1-sigma vertical accuracy: GLO-90 sigma 1.23 m (S4 NMAD) and scale 1/8 m; lidar sigma 0.1 m and 1/64 m. Pages whose valid range exceeds 65,534 steps are stored as f32 lattice values (dtype 3) instead (in the lidar pyramid: 25 of 2,166 pages, levels 3 to 12, where relief passes 1,024 m).
- Border samples are copies of the neighbours' samples (across face edges via `procgen-core` canonicalization), so a C1 interpolant and normals need no neighbour fetch.
- Coarser pages: every sample is the area-weighted mean of its four children (`terrain` guarantee 4 depends on this).
- Roughness class page (u8): class id per sample (valley floor, alluvial fan, foothill, steep, alpine, later more). Amplitude table per class in the manifest: RMS height per octave from 1 m to 512 m and the spectral slope below data resolution (research 05 values until `data-pipeline-0008` replaces them).
- Provenance page (u8): 0 measured, 1 measured older epoch spliced in, 2 inpainted, 3 inpainted plus synthetic roughness, 4 historical map, 5 procedural fill. Lets `terrain`, `ecology` and the bench know which ground is reconstructed.

**Build manifest** (`manifest.json`, small, may be committed for golden builds): build id (`NP-1991-2020/<region>/<version>`), profile, code version, every source item with checksum and datum record, fuse bias table, un-human mask version, page index (key, layer, hash, bytes), attribution.

**Package** (`$STW_DATA/builds/<name>/`): `packs/L<level>_<task>.pack` (concatenated page blobs), `index.bin` (64-byte records `<BBBBIIHHIQ32s4x`: layer, level, face, dtype, i, j, pack id, codec, length, offset, sha256 of the page bytes; sorted by layer, level, face, i, j), `packs.json` (pack id to file name), `manifest.json` (build hash and id, code version, profile, every source's catalog record with checksum and datum record, quantization, per-level pages, bytes, valid samples, f32 pages, worst quantization error, seconds; sha256 of `index.bin`), `ATTRIBUTION` (generated from the catalog), `verify.json`.

**Python API** (for bench and tools): `pipeline.read_page(build, layer, key) -> ndarray`, `pipeline.height_at(build, lat, lon, level) -> float` (bilinear on cell means; reference for tests only, not the engine's interpolant). Run anything with `python -I pipeline/run.py <module> ...` from the repo root (`$STW_DATA/.venv`).

Guarantees: deterministic (rebuild gives identical page hashes); no page mixes profiles; no runtime dependency on the network.

## Budgets

- **GPU and CPU per frame:** 0 ms. The pipeline never runs at frame time. Page decode and upload belong to `streaming`.
- **Disk:** within `terrain`'s 60 GB (plan above); raw store at most 20 GB outside builds.
- **Build time (targets, not measured):** Salt Lake Valley showcase (1,300 km^2 at 1 m, all stages) at most 2 hours on the reference machine; one GLO-30 region of 1 x 1 degree at most 10 minutes after download; global GLO-90 at most 12 hours. Measured: global GLO-90 **6 h 40 min** wall (12 workers on a machine at load 30 to 55 from other agents; level 9 5.1 h, level 8 1.1 h, levels 7 to 0 about 25 min); S4 GLO-30 tile 33 to 95 s; S4 lidar tile 387 to 447 s.
- **Network:** global GLO-90 is a one-time 71 GB download; GLO-30 regions are about 22 MB per 1 x 1 degree tile (589 GB / 26,450).

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `pipeline/datum_injection_err_m` (data accuracy) | unit suite: S4 single-mistake injections plus random shifts on S4 tiles; 5+ NGS control marks in the valley | <= 0.01 m recovered; control residual <= 0.02 m | **0.0044 m** over 23 injected cases (3 source types, `python -I pipeline/run.py normalize.injection`, 27 to 38 s); control, 6 NGS marks: our GEOID18 N vs NGS's within 3 mm, horizontal chain vs the typed-in NGS Helmert under 0.01 mm; published H + N - h within 2 cm at 5 of 6 marks (LO0477: 7.8 cm, the mark's own misfit) |
| `pipeline/seam_step_m` (data accuracy) | `valley-flyover` area: median step across collection boundaries on stable surfaces (pavement: WorldCover built, slope < 10 deg, outside the epoch-change mask; bias fitted on the other half of a 200 m checkerboard) | <= 0.02 m | **0.000 m** on tile x43y450, 2023 vs 2020 (was 0.111 m; 3,699 samples, NMAD 2.8 to 1.5 cm); per 250 m square: pavement 0.7 cm median (6 squares), flat ground 2.1 cm median, 7.0 cm p90 (44 squares; was 13.6 and 19.0); 2023 vs 2013 -0.003 m, 2020 vs 2013 -0.004 m (`data-pipeline-0006`) |
| `terrain/lidar_rmse_m` (shared with terrain; data accuracy) | `valley-flyover`, held-out lidar checkpoints, surface at data level from pipeline pages | RMSE <= 0.15 m, abs(bias) <= 0.05 m | not measured |
| `pipeline/pyramid_consistency_err` (consistency contract) | all pages of a build, `dive-orbit-to-grass` footprint first | <= 1 quantization step | **0.5 step** on every parent page of `s4-glo30-n40w112` (77) and `s4-lidar1m-x43y450` (592); border samples bit-identical (403,168 and 4,261,088 checked, 0 mismatches; face-edge test on synthetic data) |
| `pipeline/unhuman_holdout_rmse_m`, with roughness ratio 2-8 m, slope median error and closed-depression volume | quarry spike hold-out placements (6 natural steep spots, 58.8 ha mask); later every un-humaned feature on `valley-flyover` | RMSE <= 5 m at this mask size, roughness ratio 0.8 to 1.25, slope error <= 2 deg, depressions <= the real ground's (1 to 74 m^3) | biharmonic: 10.4 m mean, 0.21 to 0.25, <= 2.4 deg, up to 28,700 m^3; plus roughness and fill: 10.7 m, 0.74 to 1.37, +2.7 to +5.4 deg, 0 |
| `pipeline/human_mask_recall` | hand-labelled feature set in the Salt Lake Valley | >= 0.95 by area, false positives <= 2% on natural windows | not measured |
| `pipeline/global_bytes_gb` (disk) | global GLO-90 build | <= 35 GB | **28.37 GB** (`glo90-global`, 780,609 pages, levels 0 to 9, scale 1/8 m; 0.40x the 71.06 GB distributed); level-9 pages 19.67 GB at 4.14 bits per sample |
| `pipeline/build_reproducible` | any build twice from scratch | identical page hashes | **identical** `index.bin` (all page sha256) on rebuild from scratch, also with a different worker count; both S4 builds (GLO-30 tile 33 to 95 s, lidar tile 387 to 447 s) |

## Reference material for evaluation

- NGS datasheets and NCAT for geodetic control; GeographicLib for geoid reference values.
- Held-out lidar tiles (never used as inputs for pages they test).
- USGS Historical Topographic Map Collection (e.g. Draper 1952, Sugar House 1952 at 1:24,000) for un-humaned areas; NAIP and early aerial photos under `bench/references/` (evaluation only).

## Open questions

1. **World frame.** `core-coords` proposes ITRF2020 at epoch 2020.0; S4 used ITRF2014 at 2013.5. The pipeline adopts the `core-coords` proposal; it needs an ADR because every page depends on it.
2. **Global 30 m vs 90 m.** Settled for Phase 1 (GLO-90 local, ARCHITECTURE.md section 8), but ARCHITECTURE.md section 8's own starter table and ROADMAP Phase 1 still say global GLO-30. Those lines should be edited to match the decision.
3. **Bare earth outside lidar.** GLO-90/GLO-30 are surface models (+3 to +4 m under trees, S4). GEDTM30 (CC BY) vs FABDEM (NC) vs Copernicus minus canopy height, benchmarked on tile x43y450 (research 03 open question 8). Until then, forests sit 3 to 4 m too high outside the lidar area.
4. **UGRC license.** Until verified, 0.5 m is `research` only and the `open` build stops at 1 m in the Wasatch.
5. **Lake level and hydro-flattening.** Both lidar products hydro-flatten rivers and reservoirs; the natural lake level (4,200 to 4,207 ft) and river beds need their own derive step.
6. **What counts as human.** The 1840s valley already had Indigenous trails and burning; we only remove landforms (ADR 0004). Old mine dumps in the canyons: remove, or keep as "natural enough"? Owner call.

## Log

- 2026-12-10: Spec written, M0 to M1 (claude-agent-data). Grounded in S4 (datums, sizes, Copernicus errors), the GLO-90 bucket listing (71.1 GB), terrain-0007 roughness spectra, and the quarry un-humaning spike. Follow-up tasks `data-pipeline-0002` to `0008`; spike `0009`. Study code (not pipeline code yet) in `pipeline/studies/`.
- 2026-12-10/11: Tasks `data-pipeline-0002` to `0005` to review (claude-agent-pipe, branch `data-pipeline/0002-0005-chain`). Code: `pipeline/catalog` (11 STAC items, profile gate, ATTRIBUTION), `pipeline/normalize` (world frame ITRF2020 @ 2020.0, fail closed, injection suite), `pipeline/tile` (hpage codec, shared-lattice quantization, area-weighted pyramid, canonical borders, verify, figures), `pipeline/ingest` (GLO-90 download); 21 tests in `pipeline/tests` (`python -I -m pytest pipeline/tests`). Measured: datum injection 4.4 mm worst over 23 cases; 6 NGS marks (chain within 3 mm of NGS's GEOID18, 5 of 6 marks within 2 cm raw); pyramid consistency 0.5 step and 0 border mismatches on both S4 builds (all pages) and on 400 sampled pages of the global build; rebuilds byte-identical; lidar 0.78 MB/km^2 for the whole pyramid at 7.8 mm max error (S4 LERC 1.06 at 1 cm); GLO-90 global 28.37 GB, 100 random level-9 pages within 0.5 step of a fresh evaluation of the source. Contract changes recorded in Outputs (codec 2, no data, shared lattice, package layout) and the sample level rule (GLO-30 at 18). Land only: GEBCO ocean is `data-pipeline-0010`. Maturity stays M1 until `terrain` reads these pages in the engine. Gallery 300 (coverage, global hillshade, Wasatch zoom).
- 2026-12-11: `data-pipeline-0006` Fuse stage to review (claude-agent-pipe2, branch `data-pipeline/0006-fuse-seams`). Code: `pipeline/fuse` (shift, bias field, epoch change, feathered composite; drivers `fuse.lidar`, `fuse.copernicus`, `fuse.figures`, `pod_run.sh`), `pipeline/ingest/assets.py` (catalog-verified fetch, used to stage inputs on the pod), `tile.s4 fused` build `s4-lidar1m-x43y450-fused` with a `fuse` record (bias table, mask version, fused raster sha256) in its manifest, `tile.sources.Shifted` and `IndexedRaster`; 4 tests in `pipeline/tests/test_fuse.py`. Measured: `pipeline/seam_step_m` 0.111 to **0.000 m** (cross-validated), the 2013 collection 0.94 m off horizontally, Copernicus u = (-1.19, -0.31) m and -0.97 m against the lidar, epoch-change mask 112.4 ha. The 2013-2014 collection was not used for shape anywhere on this tile. Open: GLO-30 to lidar blending across levels; bias anchor (no absolute control in the tile); flat ground under canopy disagrees by about 2 cm per 250 m square even after correction. Gallery 321.
