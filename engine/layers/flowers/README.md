# Layer: Wildflowers (`flowers`)

**Maturity:** M2 (first live version, flowers-0002)
**Bands:** B2-B4 (petal detail down to about 20 cm; cells belong to `micro-plant`)
**Depends on:** `terrain`, `ecology`, `procgen-core`, `render-core`, grass's near-vegetation surface (ADR 0101)
**Depended on by:** nothing yet

## Purpose

Wasatch wildflowers with their stems, leaves and flowers: which species grow where, when they bloom, how they cluster into drifts, and the colour a hillside in bloom has from far away. Not responsible for grasses, sedges and the generic green forbs (`grass`), shrubs (`shrubs`), or anything finer than a petal's surface (`micro-plant`).

## What reality looks like

Fourteen species (`src/species.rs`), sizes in metres in the table there:

| Code | Species | Where | Bloom at 1,500 m |
|---|---|---|---|
| BASA3 | arrowleaf balsamroot | steppe, oak, 1,300 to 2,800 m | late April to late May |
| WYAM | mule's ears | meadow, clay slopes to 3,000 m | mid May to June |
| LUAR3 | silvery lupine | everywhere open, to 3,350 m | June, July |
| CAMI12 | scarlet paintbrush | meadow and aspen, 1,700 to 3,400 m | June, July |
| CANU3 | sego lily | dry steppe to 2,600 m | late May to June |
| PECY3 | Wasatch penstemon | steppe, oak, to 3,150 m | May, June |
| AQCO | Colorado blue columbine | aspen and basin, 1,900 to 3,500 m | June |
| GEVI2 | sticky geranium | meadow and aspen, 1,600 to 3,250 m | June, July |
| HEMU3 | showy goldeneye | meadow, 1,500 to 3,250 m | July, August |
| SETR | arrowleaf groundsel | wet meadow and aspen, 1,900 to 3,500 m | July, August (leafy from June) |
| HEMA80 | cow parsnip | aspen and wet meadow, 1,500 to 3,200 m | June, July |
| THFE | Fendler meadow-rue | aspen, 1,500 to 3,150 m | May to August |
| MECI3 | mountain bluebells | aspen, spruce-fir, wet meadow, 1,800 to 3,450 m | June, July |
| SPMU2 | Munro's globemallow | valley steppe to 2,200 m | May to July |

- **Season:** bloom moves uphill about 4 days per 400 ft (Hopkins 1918, USDA), 3.3 days per 100 m here. The same date shows different species at different heights.
- **Drifts:** forbs cluster at tens of metres and again at one to three metres. Drift share and density per species are our estimates from photos, not plot data.
- **Colour:** band averages in linear Rec.709 shaped after the flower reflectance classes in the Floral Reflectance Database (Arnold et al. 2010). **Unverified per species:** no measured spectrum of these ten has been read in. Petals transmit about as much as they reflect (van der Kooi and Stavenga); slot 4 of each colour is that share.
- Sizes and habitats: USDA PLANTS and NRCS ecological site descriptions, salvaged from the first attempt (`origin/wip/grass/0004-herb-patchiness`).

## Representation per scale band

| Band | Representation | Source | Handoff to next band |
|---|---|---|---|
| B2 (58 m to 4 km) | full-screen tint of the ground canopy: drift noise x bloom window x the plants' own projected areas | procedural, ecology communities | same threshold test as the placement, so near drifts sit inside far ones |
| B3 (3 to 58 m) | instanced meshes, levels 1 to 3 | procedural | coarse levels sized so flower and leaf areas match level 0; plants thin out from 34 to 58 m while the tint fades in |
| B4 (0.2 to 3 m) | level 0 mesh, 1,200 to 120,000 triangles, pigment patterns in the shader | procedural | `micro-plant` has only a grass blade so far |

Placement: one candidate per 0.28 m cell, integer hash of the cell address decides existence, species and variant.

## Inputs

Terrain heights (`height_at_key`), ecology community field, lakes, day of year, wind, sun and sky weights.

## Outputs (contract)

Writes the near-vegetation surface (ADR 0101). `SPECIES`, `bloom` and `elevation` are public for `sound` and pollinators.

## Budgets

- GPU: 1.0 ms proposed (Valley View profile, ADR 0019). Indicative only (L40S, shared GPU, 1080p): p50 0.40 ms in the July meadow (81,000 plants), but p99 4.4 ms, which other lanes' work inflates. Needs a run under the exclusive lock, and on the reference machine, before the 1.0 ms can be called met.
- VRAM: meshes and the bloom window (256 x 256 x 3 RGBA8, 0.8 MB). Total not measured.
- Disk: none.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| flower and leaf area of every level vs level 0, seen from 35 degrees | crate test | within 25 % (flower), 45 % (leaf) | passes |
| drift share vs table | crate test | within 0.05 | passes |
| colour change made by the plants vs by the far tint, same ground (`tools/handoff.sh`) | Albion, bench, 14 m up | 1 level per channel | up to 1.9 (Albion), 1.1 (bench) |
| pass group `flowers` p99 | `--scene flowers-meadow` | 1.0 ms | not measured |

## Reference material for evaluation

`/data/stw/refs/flowers` (outside git): 28 openly licensed photos from Wikimedia Commons with source and licence in `manifest.jsonl`. Most useful: `albion_basin_wildflowers_1` and `balsamorhiza_sagittata_hillside_0`, both public domain.

## Open questions

- Measured petal spectra for these species.
- Plot data for density: forb cover in Albion Basin.
- Lupine spikes still read as cones; real ones show fading lower flowers and a pale tip.
- Far flowers end as hard single pixels near 30 to 58 m.
- Seed heads and dried stems after bloom; today a plant out of bloom is not drawn.

## Log

- 2026-12-24 flowers-0002: first live version. The July meadow was far too lavender at a distance at first, because the tint counted petals as if nothing stood in front of them. Petals and leaves now share the view ray.
- 2026-12-24 flowers-0002: coarse levels had lost most of their colour (sticky geranium kept a quarter of its flower area, showy goldeneye a twentieth of its leaves). Levels are now fitted to level 0's areas.
- 2026-12-24 flowers-0002: after three blind reviews (all won by the newer version): leafy groundsel gives the July meadow its green volume, the stand shades its own lower leaves, plants differ in height and green.
- 2026-12-24 flowers-0002: far tint calibrated against the plants on the same ground. It had been about twice too strong in petals on the bench and too dark in leaves in the meadow.
- 2026-12-24 flowers-0002, review fixes. (1) Placement took its bloom density at a phase set by the anchor, so plants changed when the camera moved on; now by cell address, with a test that fails on the old code. (2) Petals in cloud shade were 3.4 times as red as the grass around them, now 1.5 times at a comparable shaded spot: the published sun share is that of a grey surface, and the grass around a plant takes part of its sky. (3) The far tint no longer lands on trees, hides forbs that are shorter than the grass at grazing views, and joins the canopy channel instead of posing as blades (the resolve lit crests with the sun on the mountain behind). (4) No forbs under more than 5 cm of snow. (5) Leaf colours within the measured range of lane `optics`.
- 2026-12-24 flowers-0002, denser meadows. Fourteen species. The blue spikes that reviews called solid cones were penstemon: its flowers now sit in whorls and it grows on dry slopes. Stands shade the ground under them. The plant buffer holds every candidate cell; before, a dense meadow could lose plants at the cap without a word.
- 2026-12-25 flowers-b2, meadow communities (ADR 0195, `STW_COMMUNITIES=1`, off by default). Patches of 13 plant communities with leafy herbs instead of species drifts. Won two blind reviews at Albion in July (981847391, 981861214), lost the foothill slope in May (981861398): too few balsamroot clumps, unflowered lupine in their place. Rendered and reviewed: 3d289e9e9. The next step, 8c2ba9243 (leaves beside the flowers kept in the far table, tables for seven sun heights, meshes built once), has no picture. Its coarse level change is in the shared mesh code, so it also touches the drift method's lupine.
- 2026-12-25 flowers-b2, to do next: balsamroot at the first method's density on dry slopes and lupine only where it flowers with it; taper the tips of hellebore stems without flowers (`mesh/herbs.rs`, `flowers()`); darker, less transparent hellebore leaves; thicker distant lupine; get the far cover past alpine ground in the resolve.
- 2026-12-25 flowers-b2, files only on pod 4 (stw-pod4): raw PPMs and logs in `/root/fb2-raw`, the rendered app `/root/target/flowers-b2/release/stw` (3d289e9e9). To make them again from that commit, in `engine/`: `STW_REMOTE_WT=/root/wt tools/remote layers/flowers/tools/round.sh r2 "albion slope olympus-air albion-air" "0 1"` (that pod needs `/root/fb2-rustup`, its shared toolchain is broken; elsewhere change RUSTUP_HOME in the script).
