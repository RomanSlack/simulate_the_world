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
- 2026-12-25, swarm col-herbs. Measured entries from `src/forms/` (sources in `docs/research/species/`): balsamroot, lupine, penstemon, geranium, white Colorado columbine; new rosy paintbrush (CARH4), Richardson's geranium (GERI), yellow columbine (AQFL) and bracken (PTAQ, drawn from its measured fronds). Five window layers, 20 slots, 18 used.
  - A forb stands in leaf before and after its bloom (`leafy_days`); variant 3 of each mesh is the plant without flowers. Before, a plant vanished with its last flower.
  - Plant scale 0.71 to 1.26 instead of 0.50 to 1.42: it also scales the flowers, and three species agents found them outside the measured widths.
  - Not wired: three ages of balsamroot, pale blue columbines (one in 15), red autumn geraniums, bracken patches by `bracken_plant`.
  - Withered leaves take their measured colour near and far (`dry_leaf`). Under aspen lupine, balsamroot and goldeneye are rare (Mueggler 1988, 2,137 stands).
  - Open: a bloom date slope of its own for goldeneye; aster, fleabane and yarrow (the daisy shader would tint their rays orange).
- 2026-12-25 flowers-0002, far leaves. The far tint painted leaves in their own dark green over a ground colour that is a satellite mean and already holds them; a closed stand came out as a black patch on Olympus. From 58 to 200 m the leaves now fade to their hue at the brightness of the ground under them (`terrain.color`), and the stand's shade on the ground fades out. Aspen ground without groves (`STW_ASPEN` unset) grows meadow forbs only. Flowers keep their own colour at every distance. Rendered 01:00 (RTX PRO 4500): olympus-air at the patch 96,100,67 with flowers, 95,99,66 without; no 32 x 24 block under 0.97 times its value without flowers. The check is `tools/dark.py`.
- 2026-12-25 flowers-0002, alpine ground. The alpine ground (ADR 0107) replaces the terrain's colour in the app's resolve, so it buried the far tint: at Albion from 60 m up the picture with and without flowers differed by under 1 level in the middle distance. The tint now also goes to `flowers.tint`, and the resolve lays it over alpine ground by `1 - bare`: blue drifts again, slab and snow clean. Petals return at most 95% of their light, near and far (they gave back up to 118%, found by hold-colour).
