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

- GPU: 1.0 ms proposed (Valley View profile, ADR 0019). Not known for the present density (118,000 plants placed at Albion in July). Shared runs at 1080p on an RTX PRO 4500 gave p50 3.6 to 20.6 ms with grass moving as much in the same frames, so they say nothing. Thinner scenes in quieter minutes: 0.84 ms with 93,000 plants, 0.28 ms on the bench, 0.11 ms at the owner view. At the earlier 82,000 plants Albion read 0.36 ms (L40S). Needs the exclusive lock and the reference machine.
- Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450): olympus-air 0.25 / 0.26, vv014 0.14 / 0.14, valley-trees 0.06 / 0.06, Dive at 88 m 0.10 / 0.10. The July meadow was not in this run. The RTX 4070 SUPER has not been timed on this build.
- VRAM: meshes and the bloom window (256 x 256 x 3 RGBA8, 0.8 MB). Total not measured.
- Disk: none.

## What the passes work on

Counted on the CPU with twins of `cull_cs` and `drift_fs` (`src/count.rs`, `cargo test --release -p stw-flowers count -- --ignored --nocapture`), 1920 x 1080, 25 December 2026. Counts, not times: neither a timing nor a comparison of pictures with the switches on and off has been made yet (`tools/ab.sh` does both). "Before" is 43c07f4f, the plants are those of 466242e99, before the meshes were redrawn. The hashes after do not include the texture reads that replace them.

| View | plants placed | drawn | triangles | vertices | tint hashes, before | after |
|---|---|---|---|---|---|---|
| flowers-meadow | 118,102 | 10,458 | 5.18 M | 6.81 M | 300 M | 47 M |
| the same, 35 degrees down | 118,102 | 1,118 | 3.08 M | 2.88 M | 340 M | 44 M |
| flowers-bench | 15,991 | 955 | 0.59 M | 0.65 M | 80 M | 17 M |
| owner, 25 June | 2,935 | 0 | 0 | 0 | 33 M | 3.9 M |
| olympus-air | 25,680 | 0 | 0 | 0 | 214 M | 52 M |
| Albion, 400 m, straight down | 118,102 | 0 (57,786 before) | 0 (10.9 M) | 0 (19.0 M) | 307 M | 31 M |
| owner in January | 0 | 0 | 0 | 0 | 3.6 M | 0 |

Drawn plants are never under a pixel tall from the ground (20 px at 34 to 58 m); in the meadow the coarsest level has about 2.5 triangles per pixel it covers, so its vertices are the largest cost left.

Savings, each with a switch that is on unless set to 0:

- `STW_FLOWERS_LEAN`: the wind at a plant's root is worked out once per drawn plant in the cull, not twice per vertex.
- `STW_FLOWERS_FIELD`: the drift octaves are bilinear on nested lattices, so their sum is exactly bilinear on the finest one summed. Two fields of 256 x 256 nodes around the camera (4.4 m nodes with all three octaves, 18 m nodes with the two coarse ones; 4.2 MB, half floats, within 0.1 of 255 of the noise in the test) replace the hashes wherever the footprint keeps those octaves whole.
- `STW_FLOWERS_SKIP`: the tint leaves a species as soon as the octaves left cannot reach its threshold, leaves a pixel where nothing blooms, and works out colour only where the tint shows.
- `STW_FLOWERS_HIGH`: from the height where a half-metre plant is 5 px (150 m at 40 degrees) the plants thin out and at 3 px (250 m) only the tint is left; nothing is placed there either.
- `STW_FLOWERS_VIEW`: a sphere per species against the frustum, and no cull or draw at all while the plants' ground is out of the frame. The old fixed margin also lost tall plants at the lower edge under long lenses.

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
- 2026-12-25 audit-flowers: a plant now keeps its stems and heads through all levels of detail (they had jumped by up to 34 cm), plants with only their heads in the picture are drawn at any field of view, and far drifts lose the sun in shade where no grass grows.
- 2026-12-24 flowers-0002, denser meadows. Fourteen species. The blue spikes that reviews called solid cones were penstemon: its flowers now sit in whorls and it grows on dry slopes. Stands shade the ground under them. The plant buffer holds every candidate cell; before, a dense meadow could lose plants at the cap without a word.
- 2026-12-25 flowers-0002, far leaves. The far tint painted leaves in their own dark green over a ground colour that is a satellite mean and already holds them; a closed stand came out as a black patch on Olympus. From 58 to 200 m the leaves now fade to their hue at the brightness of the ground under them (`terrain.color`), and the stand's shade on the ground fades out. Aspen ground without groves (`STW_ASPEN` unset) grows meadow forbs only. Flowers keep their own colour at every distance. Rendered 01:00 (RTX PRO 4500): olympus-air at the patch 96,100,67 with flowers, 95,99,66 without; no 32 x 24 block under 0.97 times its value without flowers. The check is `tools/dark.py`.
- 2026-12-25 flowers-0002, alpine ground. The alpine ground (ADR 0107) replaces the terrain's colour in the app's resolve, so it buried the far tint: at Albion from 60 m up the picture with and without flowers differed by under 1 level in the middle distance. The tint now also goes to `flowers.tint`, and the resolve lays it over alpine ground by `1 - bare`: blue drifts again, slab and snow clean. Petals return at most 95% of their light, near and far (they gave back up to 118%, found by hold-colour).
- 2026-12-25 fast-flowers: the same flowers for less work, five switches (see "What the passes work on"). Counted only. The tests passed at 466242e99, not yet on the merge with the far leaf fix and terrain train T8; the app compiled there but its link crashed, so no picture was made. Flowers now lean less in shelter, as the grass does.
