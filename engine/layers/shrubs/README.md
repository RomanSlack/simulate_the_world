# Layer: Shrubs (`shrubs`)

**Maturity:** M2 (first live version behind `--shrubs`, shrubs-0002 in progress, 2026-12-12). Crate `stw-shrubs`, pass `shrubs.surface`.
**Bands:** B2-B5. B0-B1 only through `ecology`'s far-field material, baked from this layer's plants (ecology rule 5); B6 (leaf and bark surface) later through `materials` and `micro-plant`.
**Depends on:** `ecology` (community mixture per cell; shrub and clone instances once ecology runs in the engine, ADR 0012), `data-pipeline` (3DEP lidar canopy per cell, data-pipeline-0011 and -0012; NEON AOP canopy spectra, data-pipeline-0013), `terrain` (heights, `terrain.normal`, albedo pages for the cell mean), `geology` (`geology.rock`: shrubs grow on the rest only; the shrub share of the ground in `C.cover`, ADR 0025 decisions 7 and 8), `light` (`light.sun_vis`, `light.sky_vis`), `procgen-core` (keys, hashes, lattices), `render-core` (visibility buffer and raster path for the near levels), `materials` (prefiltering, ADR 0010).
**Depended on by:** `ecology` (realised shrub cover and far-field bakes), `grass` (canopy cover over the herb layer), `trees-conifer` (which tall canopy is shrub, ADR 0031), `snow-ice` (gap fraction), `ground-litter` (leaf fall), `plant-motion`, `bench`.

## Purpose

`shrubs` draws every woody plant from 0.5 m to about 6 m that is not a tree: first the Gambel oak, bigtooth maple, chokecherry and serviceberry thickets and the curl-leaf mountain mahogany stands of the Wasatch foothills, which fill the lower half of the valley's view of the range, then mountain big sagebrush and rabbitbrush on the benches. It owns their shape and light at every level (aggregate thicket, clump, plant, leaf), the handoffs between levels, and their placement inside the statistics `ecology` sets.

It is **not** responsible for: which community grows where and its cover statistics (`ecology`); conifers and tall broadleaf trees (`trees-conifer`, `trees-broadleaf`); grass and forbs (`grass`); rock and the rest mosaic's non-shrub patches (`geology`); BSDF models in general (`materials`); sun shadows above the resolved scale (`light`, ADR 0011).

## What reality looks like

### Species and structure

| Species | Wasatch Front | Form | Height | Source |
|---|---|---|---|---|
| Gambel oak, *Quercus gambelii* | Foothills about 1,500 to 2,400 m; "dominates the whole elevation range" of Red Butte Canyon | Clonal: thickets of stems from one rhizome network, closed canopy inside a thicket, openings of grass and sagebrush between | 2 to 6 m (ecology estimate, UNVERIFIED) | NEON REDB site page; `layers/ecology/README.md` |
| Bigtooth maple, *Acer grandidentatum* | Drainages and north slopes, with oak; Bigtooth Maple Ravine Woodland BpS | Multi-stem small tree or tall shrub | to about 10 m (UNVERIFIED) | NEON REDB; ecology README |
| Curl-leaf mountain mahogany, *Cercocarpus ledifolius* | Rocky ridges and cliff bands, often above the oak | Evergreen, small leathery leaves, open crown | 2 to 8 m (UNVERIFIED) | ecology README |
| Mountain big sagebrush, rabbitbrush | Openings and benches | Grey-green rounded shrubs | 0.5 to 1.5 m | ecology README; S14 |

Area over the Dive AOI (LANDFIRE BpS, ecology-0003): Gambel Oak-Mixed Montane Shrubland 233 km^2 (+103 patchy, +39 continuous) and Bigtooth Maple Ravine Woodland 262 km^2, together more than any conifer community. Most of it faces the valley.

Plant geometry, leaf optics and the aggregate levels are already measured for Gambel oak and sagebrush in spikes S14 and S14b (`spikes/s14-shrubland/README.md`). They have per-leaf plants (L0), simplified plants (L1), aggregate crowns as turbid ellipsoids with a Kuusk bidirectional gap hotspot and a clump correction derived from L1 (L2), and a stand material baked from L0 tiles (L3). This layer ports that chain into the engine. It does not start again.

### Colour, mid-June, leaf-on

These are canopy-level values (Sentinel-2 B4 / B3 / B2, NIR B8). They include the canopy's own shadows and gaps, and are 2 to 4 times darker in the visible than single leaves.

- Oak bush canopy, *Quercus douglasii*, USGS splib07b CA01-QUDU 1 to 3 (Kokaly et al. 2017, doi:10.5066/F7RR1WDJ): 0.034 to 0.046 / 0.045 to 0.052 / 0.024 to 0.028, NIR 0.31 to 0.34.
- Alder-leaf mountain mahogany, *Cercocarpus montanus*, branch level, Range Creek UT, 10 June 2007 (Dennison, EcoSIS doi:10.21232/C2HM1W, ODC-BY; band means computed by us): 0.030 to 0.037 / 0.043 to 0.051 / 0.026 to 0.031, NIR 0.20 to 0.24.
- Skunkbush sumac canopy, same dataset, July 2009: 0.036 to 0.048 / 0.046 to 0.068 / 0.028 to 0.036.

**Measured: NEON REDB canopy reflectance (data-pipeline-0013, 2026-12-12).** No published canopy or leaf spectra exist for these species (splib07b, EcoSIS, NEON field spectra and USFS reports searched), so we measured them from NEON's airborne imaging spectrometer:
- Source: DP3.30006.002 bidirectional reflectance mosaic, REDB flight 2026-07 (leaf-on), 1 m, CC0, provisional; canopy height DP3.30015.001 from the same flight. Solar zenith 41 to 44 deg, azimuth 99 to 102 deg (morning).
- Pixels: 8 tiles of 1 km within 6 km of REDB (E/N UTM 12N: 432000/4513000, 432000/4514000, 432000/4517000, 431000/4519000, 433000/4516000, 434000/4516000, 434000/4517000, 435000/4517000). Community from LANDFIRE LF2016 BpS, CHM in the community's height band, NDVI >= 0.6. "Sunlit" is the brighter half by NIR.
- Band means (Sentinel-2 B4 / B3 / B2, NIR B8), pixel-weighted over the tiles:

| Community (BpS) | CHM band | Pixels | All canopy pixels | Sunlit half |
|---|---|---|---|---|
| Gambel oak (11070-11072) | 1.5 to 6 m | 131,756 | 0.030 / 0.054 / 0.026, NIR 0.361 | 0.034 / 0.064 / 0.029, NIR 0.431 |
| Bigtooth maple (10120) | 3 to 15 m | 2,571,543 | 0.022 / 0.052 / 0.023, NIR 0.360 | 0.027 / 0.067 / 0.028, NIR 0.452 |
| Curl-leaf mahogany (10620) | 1.5 to 8 m | 329,596 | 0.029 / 0.054 / 0.026, NIR 0.354 | 0.031 / 0.063 / 0.028, NIR 0.412 |
| Oak and maple thicket (all four codes) | 1.5 to 6 m | 1,766,408 | 0.025 / 0.050 / 0.024, NIR 0.344 | 0.030 / 0.061 / 0.028, NIR 0.424 |

- Against the stand-ins: the oak thicket is redder-darker than splib's oak bush (B4 0.025 against 0.034 to 0.046), with the same green and blue; mahogany is close to Range Creek's *C. montanus* in the visible and much brighter in NIR (0.35 against 0.20 to 0.24, canopy against branch level). Per-tile spread of the means: B4 0.018 to 0.043, so tile-to-tile variation is larger than the species differences.
- Caveats: communities are potential vegetation, not species-verified crowns (BpS maps much of the canyon's oak as maple ravine woodland, which is why the thicket class exists); the geometry is one morning flight, so use these at their phase angle or through the L2 BRF model. Shrubs-0005 uses the thicket row for oak and maple and the mahogany row for mahogany, replacing the stand-ins.

### What the valley view shows

vv014 (`$STW_DATA/refs/valley-view/photos/vv014.jpg`) is the Olympus west face from about 3 km, 11 June 2008, 18:52 local. The lower slopes are closed dark-green thickets with a fine clumpy texture and few openings. Lit vegetated pixels in rows 65 to 92% measure L*a*b* 37.9 / -9.9 / +14.9, with 7% tan (other) pixels. The engine today (geology field v18, `--rock`) gives 47.2 / -5.8 / +15.4 with 50% tan: 9 L* too bright, half grass, and no thicket structure (geology `experiments.jsonl`, `rest-colour-vs-photo`).

## Representation per scale band

The level is chosen by the **clump's size in pixels**, not by distance. At vv014's 16 degree field of view one pixel is 0.44 m at 3 km, so a 3 m oak clump is 7 pixels: resolved structure, which ecology's distance trigger (1.5 km at 60 degrees) would miss.

| Level | When (clump diameter in pixels) | Representation | Source | Handoff to the next level |
|---|---|---|---|---|
| B0-B1 | n/a | ecology's far-field material, shrub stratum baked from this layer (ecology rule 5) | community fields | ecology's |
| L3, thicket material | under about 2 px | Per pixel, prefiltered: cover, mean tone and mean self-shadow of the L2 pattern below, S14b's L3 table (phase-angle bins). The cell mean is pinned to terrain's albedo pages (rule 4, as the conifer stand's view-mean factor) | lidar height histogram per cell, community, spectra | blended by footprint between 1 and 2 px per clump (ADR 0010), never a hashed hard swap (S14b's L2-L3 swap failed the pop gate by 60 to 350x) |
| L2, aggregate clumps (`shrubs.surface`) | about 2 to 40 px | Compute pass over the pixels of the rest: one turbid ellipsoid per placed clump (planet-fixed level-23 lattice, 1.2 m, a clump where the cell's hash is under the local cover, size from the height histogram), traced analytically per pixel. S14b's Kuusk hotspot and clump-correction tables give within-crown shading, plus the clump's cast shadow on the ground inside the cell. Writes radiance in terrain shade units with a coverage, composited by the resolve over the rest after geology's split and before the conifer stand | as L3; ecology clone and shrub instances replace the hash placement when ecology runs (same keys from then on) | L1 per plant at 20 to 30 m (S14b), blended by footprint |
| L1-L0, plants and leaves | over about 40 px | S14's simplified plants and leaves through render-core's raster path (S14b: the software tracer is 11x over T at 5 m) | ecology instances | B6 later (`micro-plant`) |

## Inputs

- **Placement statistics per 38 m cell (interim, before ecology runs in the engine):** lidar_canopy v2 (data-pipeline-0012, forest1). Per cell it gives the shares of 1 m columns by highest multi-return height: 0.5-1, 1-2, 2-3, 3-6 and over 6 m. The first three sum to `shrub` and the last two to `tree`. In oak and maple communities the 3-6 m class is shrub canopy, not conifer (ADR 0031, proposed). Where lidar is missing, ecology's community cover.
- **Community:** ecology's community mixture (`stw-ecology`, ecology-0005) for the species split and the 3-6 m rule.
- **`geology.rock` and `C.cover`:** shrubs grow on the rest only. The share of the ground that is shrub is the same number for geology's rest mosaic (ADR 0025 decision 8) and for this layer's clumps (rule 4). Where this layer draws clumps, the mosaic's shrub patches hand over to them.
- **Spectra:** data-pipeline-0013, measured (NEON REDB canopy reflectance per community, table above).

## Outputs (contract)

- `shrubs.surface` (Rgba16Float, frame size; built): rgb radiance of the shrubs and the ground between them in terrain's shade units with `light.sun_vis` applied, a the weight the resolve mixes it with over the rest (1 where the cell has shrub cover, 0 where this layer draws nothing). Above 1, a - 1 is the share of the conifer stand's weight that is shrub here (foothill zone, ADR 0095). The resolve composites it like `trees_conifer.stand`: T = lerp(T_rest, S, a) on the rest part, before the stand; rock stays rock.
- Interim (shrubs-0002): the CPU twin of the cover lookup is `ShrubCover::cell`; the realised-cover pages below are not built yet.
- `shrubs.cover` (CPU `ShrubField::cover(level, face, ci, cj)` and a GPU page buffer): realised shrub cover and mean height per cell. Ecology's bakes and grass's double-count rule read this.
- `shrubs.near` (raster pass, `src/near.rs`, with `--trees`): crowns within 160 m as stems and leaves, drawn into `trees_broadleaf.surface` and `vis.depth` in that contract's units (ADR 0095).
- Pixels the pass does not cover have a = 0, and consumers read nothing else from them.

## Budgets

These come from ADR 0017 (vegetation frame budget), which already has a `shrubs` line. No amendment is needed:
- fixed-cost cap: 0.05 ms at B2, 0.15 ms below 1 km (reference GPU, p99, 1920 x 1080);
- full-screen target T: 0.75 ms at B2, 2.75 ms below 1 km.

The L2 clump pass aims at 0.25 ms when thickets fill the lower half of vv014. It must return early on pixels without shrubs, so that its fixed part stays under the cap. In the Valley View profile, ADR 0019 allows 4.17 times these.

VRAM: under 16 MB (one Rgba16Float target and per-cell pages). Disk: per-cell pages, under 50 MB for the HLS box.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `shrubs/vv014_lower_de` (Delta E of lit vegetated pixels, rows 65 to 92%, alignment-free; `tools/score_lower.py`) | vv014 | under 5 | 8.28 with `--shrubs` (main 8.00; 10.2 was geology v18 without the stand) |
| `shrubs/vv014_lower_tan_share` | vv014 | within 0.1 of the photo (0.07) | 0.149 (main 0.146) |
| `shrubs/vv014_clump_band` (DoG band energy at 2 to 8 px on the lower slopes, ratio to the photo) | vv014 | 0.7 to 1.4 | 1.35 with the stand (main 1.24); the shrub pass alone 0.96 (no stand 0.48) |
| `shrubs/canopy_brf_err` (data accuracy: L2 and L3 BRF against the L0 reference and against NEON REDB canopy reflectance per species at the flight's geometry) | S14 goniometer; REDB pixels | 3% mean, 8% worst (S14 gate) | S14b oak L2 8.3% / 28.5%; L3 5.1% / 23% |
| `shrubs/cell_mean_err` (view mean against terrain albedo per cell) | vv014, west-face stand | under 2% | n/a |
| `shrubs/handoff_pop` (resolved pop per handoff, ADR 0010 Amendment 1) | approach path 5 km to 1 m | 1e-4 | S14b 6e-3 to 3.5e-2 (hashed swaps) |
| GPU p99 against the cap and T (ADR 0017 single-mass and fixed-cost benches) | vv014; S14 shrubland approach | within the cap and T | p50 0.41 ms vv014, 0.08 ms owner view (L40S, shared lock, not a timing run); no reference-GPU number |

## Reference material for evaluation

vv014 and the valley-view set (`$STW_DATA/refs/valley-view/photos/`); NEON REDB AOP reflectance, RGB and canopy height (once extracted); the Range Creek spectra above; S14's brute-force references.

## Open questions

1. Until lidar_canopy v2 arrives, how much of the west face's "tree" cover is oak? Ecology's community can split it per cell in the meantime.
2. Autumn: maple turns red and oak brown in October. Phenology bins come from ecology and are out of scope for M2.
3. Sagebrush on the benches: the same L2 pass with S14's sagebrush clump and tables (shrubs-0007).
4. S14b's L2 still fails hot sun by 1.9 to 3.0 levels at 50 to 300 m, and the oak hotspot is 12% high. The engine port inherits this until the shoot-level phase function or per-crown baked tables land (S14b's path).

## Log

- 2026-12-12 (shrubs-0001, claude-agent-rock1): spec written from geology's vv014 rest measurement, the canopy-spectra search and S14/S14b. The lead approved the direction: an analytic clump pass with a pixel-size trigger, a prefiltered thicket below 2 px, and one share with geology's mosaic. Code waits on materials-0008.
- 2026-12-12 (data-pipeline-0013, claude-agent-rock1): NEON REDB canopy reflectance measured per community (8 tiles, 4.8 M canopy pixels); stand-ins replaced in the spectra section.
- 2026-12-12 (claude-agent-rock1, for the lead): terrain v4-june albedo against NEON REDB 1 m bidirectional reflectance aggregated to the same level-18 cells (`pipeline/studies/neon_albedo_check.py`, 10 tiles, 6,350 cells, NEON flown July, terrain window June). Hue overall matches (r/g 0.67 vs NEON 0.66) but v4 is 18 to 19% brighter in R and G, and holds only about 55 to 65% of the open-to-thicket contrast: open cells (lidar cover under 0.2) r/g 0.84 vs NEON 0.93 (too green, part season), closed thicket cells R 1.39x, G 1.24x NEON (too bright). v3 and v4 agree within 4% in every slope and aspect bin, so the topographic C-correction does not over-brighten steep slopes. The far-field "uniform green" is contrast compression in the albedo, not a hue bias.
- 2026-12-12 (claude-agent-rock1): NEON PSF test (`pipeline/studies/neon_psf_check.py`). With an HLS-like blur (sigma 15 m), HLS and v4 keep 66 to 74% of NEON open-to-thicket contrast, so the loss is HLS radiometry (HLS = 0.55 to 0.70 x NEON plus an additive 0.015 to 0.035), not resolution. Fix at cell level in the albedo build by lidar-cover un-mixing (terrain-0033), not in the L3 sub-cell term (rule 4 keeps cell means). Brightness excess (v4/NEON 1.20 / 1.18 / 1.04) is mostly sun-zenith normalisation (MODIS noon about 18 deg against NEON 37 deg: +4 to +10% by NEON kernels) plus atmosphere; phenology (NEON day 185) explains about 4% of G only. This feeds the L3 phase table: about 5 to 10% darker than the albedo pages at afternoon sun.
- 2026-12-12 (shrubs-0002 / 0004, claude-agent-shrubs1): crate `stw-shrubs` and the live pass `shrubs.surface` behind `--shrubs` (off by default). Per pixel: the cell's canopy share from data-pipeline-0015's lidar cover (`tools/build_cover.py` to `$STW_DATA/derived/shrubs/cover/v1`, 672 x 389 level-18 cells on face 4, 1 MB; 0.5 to 3 m everywhere, plus 3 to 6 m in oak, maple and mahogany communities), thicket patches from planet-fixed fBm (2 to 64 m) shifted toward 12 m concavities and north aspects within the cell, analytic spheroid crowns on a 2 m lattice where they resolve (ray test, existence by hash against the patch probability at the crown, shadows by a second ray), the gap ground solved from terrain's albedo (rule 4) with the NEON thicket canopy. Canopy shading is normalised to the albedo's reference geometry (nadir, June noon), so the directional term exists and rule 4 holds there. The stand leaves oak, maple and mahogany to this layer (`Stand::leave_to`, forms row 7 y; row 7 z is the deciduous share). Scores (L40S, `--warm 400`, `tools/score_lower.py`): vv014 lower Delta E 8.00 main to 8.28, tan 0.146 to 0.149, clump band 1.24 to 1.35; the shrub pass alone (`--no-forest`) gives clump band 0.96 of the photo. The owner view's foothills gain visible thicket patches (gallery 2020, 2021). orbit_shots_check 6/6 with and without the flag. **Why vv014 does not move:** (1) the conifer stand composites after the shrubs and draws every non-thicket community, and most of vv014's lower band is mixed-conifer BpS although the lidar there says 0.20 shrub, 0.26 at 3 to 6 m and only 0.10 over 6 m (ADR 0031's question, forest1's call); (2) rule 4 pins the cell mean, and the photo's lower slopes are 5 L* darker than the albedo-pinned mean at a near-hotspot geometry, so no mean-keeping shrub term reaches it. Bugs found by looking: ecology's sagebrush classes drew shrubs over the city on the owner valley floor (outside the lidar box only thicket communities draw now); gaps solved up to 3x albedo showed as pale speckle (cap 1.8x). Open: a pale speckled patch remains at vv014's bottom centre; trees-broadleaf still draws Gambel oak instances inside 3 km on top of the thickets.
- 2026-12-12 (look fixes after the lead's and owner's review of gallery 2021, claude-agent-shrubs1): a crown's lower parts are now hidden at oblique views (they were drawn in shade, which with gap hiding double-darkened the canopy); patch edges are prefiltered by the unresolved octaves' variance (ADR 0010) with fBm exponent 0.35, so they soften at range and fray near; the concavity ring scales with the footprint (12 m near, 4 px far) so thickets run down drainages at every range; cover grid v2 (`stw-shrubs-cover/2`) adds the over-6 m share, thicket communities draw all their woody canopy (maple and box elder to 10 m were drawn by nobody after the stand left them), each crown takes a height class by hash, and gaps get patch-scale cast shadows h cot(sun elevation). Owner-view thicket pixels L* 35.7 -> 36.9, b* -12.7 -> -8.5 (main's same pixels 46.7, +0.3). New `tools/texture_scale.py` (energy per octave of log luminance in a foothill box): peak photo 2-4 px (vv001) and 1-2 px (vv009), main 32-64 and 16-32, shrubs 8-16 and 4-8. vv014 lower Delta E main 7.58, shrubs 7.92. Emergent tall crowns at range (4 m lattice, footprint-filtered, own shadows) were tried and reverted: 1-2 px energy +0.006, +0.3 ms. **Not yet:** height does not read at 8 to 15 km. The photo's darks are single crowns at 1 to 4 px, lit tops beside shadows; ours are darker continuous patches with no lit tops. Next: canopy colour first (the NEON B2 band 458-523 nm stands in for sRGB blue; vegetation reflectance rises across it, so the canopy is too blue, UNVERIFIED until the band means are recomputed with sRGB weights from the 426-band tiles), then the tall crowns with lit-top contrast.


### 2026-12-12 | shrubs-0008, winter gaps (ADR 0047 proposed)

The winter pass estimates cover above the snow and returns exposed crowns.
The ground shader supplies the gaps. Blend over the first 3 cm of local
depth to avoid a switch at zero. Crown normals and wind modulate retention
on resolved shrubs. The distant mean uses load and wind speed. Snow depth
uses the camera sample, so coverage on distant slopes remains approximate.
Trial 01 to 03 crop mean (8-bit luma) was 128.02, 110.43, 121.39.
The second pass hid too much bright snow. The final cover still lacks
resolved winter twigs. No claim of a measured local snow history.

### 2026-12-13, shared surface wind (weather-0006, review)

Resolved crowns inverse-shear the camera and sun rays above the ground plane with a 0.38 s filtered response. The normal uses the inverse transpose. Static retention reads the mean wind. Coarse cover retains the statistical average. See [proposed ADR 0074](../../docs/decisions/0074-surface-wind.md).

### 2026-12-13, terrain wind (weather-0009)

ShrubFrameInput.shelter takes the same 8 by 8 terrain speed grid as grass. Camera and sunlight rays use the same local shear evaluated at the ground sample. Shadow alignment is approximate across a crown because each ground sample has a slightly different wind. See [ADR 0075](../../docs/decisions/0075-terrain-wind.md).

### 2026-12-24, foothill thickets and near shrubs (swarm lane, ADR 0095 proposed)

- **Lattice bug.** Crowns used the pixel's position twice (`sub + cs * 256` with `cs` already absolute), so they were half size and slid with the camera. Fixed; the view and sun rays now walk the lattice (8 and 4 stations of 27 cells).
- **Who draws the brush.** Below 2,150 m (gone by 2,450 m) the 0.5 to 6 m canopy is shrub in every community and closes to 1 - (1 - s)^1.8, also outside the lidar box in oak and maple communities. The stand, the near conifers and trees-broadleaf's oak leave those places. Below 1,480 m a sagebrush community is always open steppe (16% cover).
- **Colour.** Canopy hue goes through the shared band matrix (ADR 0117), then is fitted between two photographs. vv014 lower slopes: r/g 0.67 and 0.68 against 0.67 and 0.70 in the photo; b/g 0.61 against 0.45 to 0.47 (still too blue, partly air light); luminance 1.4 to 1.6x the photo. The terrain albedo is 24 to 39% too bright on closed thickets, so in the zone the canopy is no longer stretched to reach it, and gaps stay under 1.1x the albedo.
- **Shade.** Darks (5th percentile over mean) at vv014 went from 0.18 to 0.28 (photo 0.33 to 0.35): scattered light inside the canopy, raggeder outlines, leaf relief to 3 px.
- **Near.** `shrubs.near` draws the same crowns as stems and leaves within 110 to 160 m and into the trees' sun depth map within 45 to 60 m. Heights come from the cube-sphere's level-22 nodes, so two placements agree bit for bit where they overlap (`overlapping_rasters_agree`). Thicker stems and bare lower crowns after the scout-crowns measurements were tried and lost a blind review (experiments n11).
- **Blind reviews against the base:** vv014, low flight, inside the oak (narrowly) and the sagebrush flat all picked the new version.
- **Not yet:** vv009's far front still has patches (std over mean 0.21 against 0.10 in the photo; it was 0.27 before the far statistics came from `veg_view` and the openings from ADR 0122). Crowns at vv014's lower edge read as trees: about half the size would fit, which needs a finer lattice. Far conifers among the brush are not drawn. The patch shift is read from the depth buffer on the GPU and from the height grid on the CPU, so a few oak crowns at patch edges exist in only one of them. Shaded slopes: the albedo floor of `shade` darkens them (audit-light).

### 2026-12-24, grown steppe shrubs (swarm lane sage, ADR 0126 proposed)

- `src/grow.rs` grows 19 individuals of five species (big sagebrush, rubber rabbitbrush, bitterbrush, snowberry, serviceberry) at start-up: counts and memory in the log line at start. `src/steppe.rs` draws them from arm's length to 300 m (`shrubs.steppe`, `shrubs.steppe_sun`) on the lattice of `shrubs.surface`. `shrubs.near` keeps oak, maple and mahogany.
- A drawn leaf that stands for n leaves shows their mean light plus 1/sqrt(n) of one leaf's own deviation. Without this, crowns past 30 m are pale confetti.
- Hue: clean measured leaves alone make a mint crown (green/red 1.06; whole crowns in Rush Valley measure 0.83). Dead leaves held where no sky reaches bring the rendered crown near the hue of `SAGE_HUE` (r/g 0.97 to 1.01). Recolouring the leaf gave the same mean and was dropped: the leaf is measured. `DEAD_IN` (share of dead leaves per species) is UNVERIFIED.
- **Check the cloud first.** The owner pose at 2012-06-25 21:00 UTC is in a cloud's shadow with `--clouds`. The plants looked dark and blue there, and self shadow was blamed until `--sun-vis-debug cloud` showed no sun at all. `tools/steppe_look.sh` therefore renders without clouds by default.
- `tools/remote` deletes `out/` on the pod at every sync: a second call kills a queued render. Write outputs outside the worktree.
- Fast review without the engine: `cargo run --release -p stw-shrubs --example steppe_sheet` (modes rows, near KIND, lod KIND, field), about 10 s a sheet; it prints the mean reflectance of the plant pixels.
- Home valley: the sagebrush of photo vv009 is a closed dome down to the grass, so young and middle-aged plants carry low heads all round the rim; only old ones open up and show their trunks.
- Leaves that stand for many take the light of a smooth dome instead of one point's shadow: at vv009 each was a 3 px flake, white or black.
- Shade: crowns in cloud shadow were 26 to 34 sRGB against 63 in a photo. Sky light passed on by leaves and light off shaded ground were missing. The sunlit crown rose with it to 0.094 0.097 0.070 (measured 0.094 0.078 0.049).
- Hand-over with valley-floor (agreed 23:29): these plants thin out by hash from 240 to 300 m; `Materials::sage_near` starts theirs at (240, 300).
- Sizes and mix are measured (Utah DWR range trend, 86 sites, from lane sp-rabbitbrush-bitterbrush): sagebrush 0.60 m tall on the benches, 0.80 m on the deep valley floor; rabbitbrush 1 plant in 16 (was 1 in 4); bitterbrush lower and wider than sagebrush.
- **Two sources of cover left a hole.** The materials' steppe reads the whole community map, `shrubs` only its "wasatch" crop: at vv001 (West Jordan) no plant stood within 300 m while theirs were faded out. `SteppePlacement` now falls back to the same level-18 pages and the same shares.
- Four indexed vertices per leaf instead of six, and dropped leaves leave before the light march: same image, owner view 1.89 to 1.25 ms (fastest frames, RTX 4090, shared pod). Medians on that pod are noise (1.2 to 36 ms for one build).
- `STW_STEPPE_SHRUBS=0` turns these plants off; the standing steppe then draws all sagebrush.

### 2026-12-25, sagebrush grown as wood first (swarm lane sage-b2, ADR 0194 proposed, off by default)

- **Form, `STW_SAGE_B2=1`: won both blind pairs** against ADR 0126 in the same places and sizes, one picture 20 degrees down and one looking out over the flat. `src/fan.rs` places shoot tips first, in leaning tufts with flat tops and a few low limbs; the wood is that set split in two across its widest spread, again and again. Leaves only on the last upright shoots. Five ages of sagebrush (0.32 to 1.08 m, two individuals each), five of rabbitbrush.
- **Place, `STW_SAGE_B2_PLACE=1` on top: lost its blind pair very clearly.** It grows the bushes of the materials' standing steppe (`stw_materials::steppe::bushes`, `SteppePlacement::standing`) up to 160 to 220 m: 30,190 plants where the crown lattice has 67,494, far too few and too small near the eye. The hand-over at 160 to 220 m has not been judged. Change `march` or `densities` and `bushes` in one commit.
- **Not checked:** the two winning pictures ran without `--materials`, because the old binary tied the placement to it. The form on the crown lattice with `--materials` has never been rendered; the code for it passes `cargo check`. No flight, no snow, no other season, no mean colour at 100 to 600 m.
- **What the judge still sees:** too blue and turquoise (turn about 20 degrees to green, a quarter less saturation); far bushes close to smooth even cushions; all plants equally healthy, no half dead ones; rabbitbrush a blurred green ball. Beyond the last bush the plain is bare, in both.
- **Crown colour** on `steppe_sheet` (flat target, sun 50 degrees, day 200), before the last change to the low limbs: 0.105 0.111 0.077 from 1.6 m, ADR 0126 plants 0.092 0.093 0.067 in the same places, measured crowns 0.094 0.078 0.049.
- **Cost:** 24 plants, 1,486,651 leaves, 147,663 pieces of wood, 54.7 MB (ADR 0126: 19, 1,452,866, 112,921, 51.9 MB), at two triangles each 3.27 M against 3.13 M in the library. Triangles drawn per frame were not counted. `shrubs_steppe` p50, 67,494 plants, RTX PRO 4500, shared: 12.8 against 11.3 ms (20 degrees down), 10.4 against 5.6 ms (looking out). One run each with other jobs on the card: good for "not cheaper", not for a number.
- `steppe_sheet` has no ground depth: the 12 cm of stem below ground show there and make plants look like small trees. Judge feet in the engine. `steppe_sheet OUT steppe` shows either growth at the standing steppe's own bushes.
- **Fails with the form on:** `STW_SAGE_B2=1 cargo test -p stw-shrubs` stops at `plants_are_dense_and_bounded`: Sagebrush 0 (0.32 m) reaches 0.60 m with its seed stalks and 0.34 m of radius for 0.22 (limits 1.6 and 1.5 times). Plants after it were not reached. Shorten `panicle` for young plants and pull in the low limbs; do not widen the test. A plain `cargo test` never grows these plants. Clippy: `needless_range_loop` in `fan.rs` `snag` (other findings are in `steppe.rs` and in `materials/tests/support/crowns.rs`). Found after the last build of the night, so not fixed.
- **Open:** a jump of more than 128 m places the plants inside the frame (from ADR 0126's pass; reviewer 3).
