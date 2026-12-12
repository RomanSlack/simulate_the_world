# Layer: Shrubs (`shrubs`)

**Maturity:** M1 (Specced, shrubs-0001, 2026-12-12). No crate yet.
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

**Missing: canopy reflectance for Gambel oak, bigtooth maple and curl-leaf mahogany.** We found no published canopy or leaf spectra for these species in splib07b, EcoSIS, NEON field spectra (DP1.30012.001 has no Utah sites) or USFS reports. The source is NEON's airborne imaging spectrometer over Red Butte Canyon (REDB, 40.784 N, -111.798 W): DP1.30006.001 flightline reflectance (426 bands, 1 m, CC0; flights 2022-05, 2023-04 and 2026-07), with the RGB camera (DP3.30010.001) and canopy height (DP3.30015.001) to select pure oak and maple crowns. Extraction is data-pipeline-0013. Until then, oak and maple use the oak bush canopy values and mahogany the *C. montanus* ones, labelled as stand-ins. The two sources agree to about 0.005.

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
- **Spectra:** data-pipeline-0013 (NEON REDB canopy reflectance per species), stand-ins until then.

## Outputs (contract)

- `shrubs.surface` (transient, Rgba16Float, frame size): rgb radiance in terrain's shade units with `light.sun_vis` applied, a the shrub coverage of the pixel's rest. The resolve composites it like `trees_conifer.stand`: T = lerp(T_rest, S, a) on the rest part, before the stand.
- `shrubs.cover` (CPU `ShrubField::cover(level, face, ci, cj)` and a GPU page buffer): realised shrub cover and mean height per cell. Ecology's bakes and grass's double-count rule read this.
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
| `shrubs/vv014_lower_de` (Delta E of lit vegetated pixels, rows 65 to 92%, alignment-free) | vv014 | under 5 | 10.2 |
| `shrubs/vv014_lower_tan_share` | vv014 | within 0.1 of the photo (0.07) | 0.50 |
| `shrubs/vv014_clump_band` (DoG band energy at 2 to 8 px on the lower slopes, ratio to the photo) | vv014 | 0.7 to 1.4 | not measured |
| `shrubs/canopy_brf_err` (data accuracy: L2 and L3 BRF against the L0 reference and against NEON REDB canopy reflectance per species at the flight's geometry) | S14 goniometer; REDB pixels | 3% mean, 8% worst (S14 gate) | S14b oak L2 8.3% / 28.5%; L3 5.1% / 23% |
| `shrubs/cell_mean_err` (view mean against terrain albedo per cell) | vv014, west-face stand | under 2% | n/a |
| `shrubs/handoff_pop` (resolved pop per handoff, ADR 0010 Amendment 1) | approach path 5 km to 1 m | 1e-4 | S14b 6e-3 to 3.5e-2 (hashed swaps) |
| GPU p99 against the cap and T (ADR 0017 single-mass and fixed-cost benches) | vv014; S14 shrubland approach | within the cap and T | n/a |

## Reference material for evaluation

vv014 and the valley-view set (`$STW_DATA/refs/valley-view/photos/`); NEON REDB AOP reflectance, RGB and canopy height (once extracted); the Range Creek spectra above; S14's brute-force references.

## Open questions

1. Until lidar_canopy v2 arrives, how much of the west face's "tree" cover is oak? Ecology's community can split it per cell in the meantime.
2. Autumn: maple turns red and oak brown in October. Phenology bins come from ecology and are out of scope for M2.
3. Sagebrush on the benches: the same L2 pass with S14's sagebrush clump and tables (shrubs-0007).
4. S14b's L2 still fails hot sun by 1.9 to 3.0 levels at 50 to 300 m, and the oak hotspot is 12% high. The engine port inherits this until the shoot-level phase function or per-crown baked tables land (S14b's path).

## Log

- 2026-12-12 (shrubs-0001, claude-agent-rock1): spec written from geology's vv014 rest measurement, the canopy-spectra search and S14/S14b. The lead approved the direction: an analytic clump pass with a pixel-size trigger, a prefiltered thicket below 2 px, and one share with geology's mosaic. Code waits on materials-0008.
