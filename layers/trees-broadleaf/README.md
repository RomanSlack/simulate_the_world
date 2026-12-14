# Layer: Broadleaf trees (`trees-broadleaf`)

**Maturity:** M1 (Specced; a first live version runs behind `--trees`)
**Bands:** B3 to B5 (about 3 km to 10 cm)
**Depends on:** `ecology` (community field, placement contract, ADR 0012), `procgen-core` (placement lattice, seeds), `planet-shape`, `terrain` (ground height), `render-core` (frame graph, `vis.depth`), `lighting-gi` (`light.sun_vis`), app material resolve
**Depended on by:** `ecology` (realized crown aggregates, later), `lighting-gi` (casters, later), `grass` and `shrubs` (stem exclusion, later)

## Purpose

Deciduous broadleaf trees as individual plants: Fremont and narrowleaf cottonwood, box elder and peachleaf willow in lowland riparian corridors, and Gambel oak stems, wherever ecology's community field puts them. Their form, leaves, bark and light. Not responsible for where trees stand or which species (that is `ecology`, ADR 0012), conifers (`trees-conifer`), shrub-form willows and coyote willow thickets (`shrubs`), or the far-field canopy colour seen from tens of km (ecology's material bake).

## What reality looks like

| | Fremont cottonwood | Narrowleaf cottonwood | Box elder | Peachleaf willow | Gambel oak (Wasatch) |
|---|---|---|---|---|---|
| Height | 12 to 25 m | 10 to 18 m | 8 to 15 m | 6 to 12 m | 2 to 5 m in thickets (to 10 in ravines) |
| Crown | broad, open, flat topped, width about height | narrow, ascending branches, width about half the height | broad, irregular, rounded | irregular rounded, drooping twigs | clonal mottes: dense, foliage from near the ground, open grass between clumps |
| Stem | one short massive trunk forking low into 2 to 4 limbs | single, slender | short, often divided near the ground | 1 to 4 leaning stems | many crooked ramets from one root system |
| Leaf | deltoid, coarse teeth, 5 to 7 cm, bright yellow-green, glossy | lanceolate 5 to 10 x 1 to 2.5 cm | pinnate, 3 to 7 ovate leaflets | lanceolate 5 to 12 cm, pale below | deeply lobed 7 to 15 cm, dark glossy |
| Bark | thick, deep furrows, grey | smooth grey-green, furrowed at the base | light grey-brown, shallow furrows | brown-grey, furrowed | grey, rough, scaly |

Sources: USDA Silvics of North America vol. 2 (Burns and Honkala 1990), USDA PLANTS fact sheets. Wasatch Front valley trees sit in the lower half of the ranges (semi-arid, about 400 mm precipitation).

- **Corridors.** Lowland riparian woodland along the Jordan and the canyon creeks (Mill Creek about 1 km south of the standpoint): linear green corridors 50 to 500 m wide (ecology README). LANDFIRE maps them as Inter-Mountain Basins Montane Riparian Systems, 1 to 3 pixels (30 to 90 m) wide near the standpoint.
- **Leaf optics** at the render channels 630 / 550 / 445 nm: reflectance about 0.05 / 0.12 / 0.04, transmittance about 0.04 / 0.10 / 0.02 (LOPEX93, PROSPECT-5 at chlorophyll 35 to 50 ug cm^-2). Backlit leaves glow yellow-green: transmitted green is close to reflected green.
- **Crown structure.** Leaf area index of isolated deciduous crowns 2 to 4 (on crown projected area). Leaves are clumped on shoots (clumping index about 0.6 to 0.8), so crowns have holes at every scale.

## Representation per scale band

| Band | Representation | Source | Handoff |
|---|---|---|---|
| B3 (3 km to 300 m) | LOD2 archetype: trunk and scaffold tubes, 1 in 10 leaf cards at sqrt(10) the edge, card alpha prefiltered to a round clump of the same mean | procedural (grow.rs), placement from ecology | instance appears once the tree is 1 px tall; far field below that is terrain's measured albedo (to be ecology's bake) |
| B4 (300 m to 20 m) | LOD1: branches over 5 cm, 1 in 3 cards at sqrt(3) the edge | procedural | LOD switch by tree height on screen: 70 px |
| B5 (20 m to 0.1 m) | LOD0: branches over 12 mm, every card, every leaf drawn analytically on the card (shape, midrib, per-leaf tilt and colour) | procedural | 350 px |

LOD switches keep the crown's leaf area (cards x area constant), so a crown's mean cover does not jump; individual cards do pop (stage 2: dithered cross-fade).

## Inputs

- `ecology`: `CommunityField` (state and cover pages), community table (tree cover per community). Species weights within riparian communities are a PLACEHOLDER here (`species.rs`) until ecology publishes them (ecology-0006).
- `procgen-core`: `PlacementSpec`, `candidates`, `survives_q`, `LayerSeed`.
- `terrain`: CPU `height_at(lat, lon, 22)` for tree bases (through the app, as a closure).
- Per frame from the app: camera, camera-relative view-projection, sun direction, terrain's direct and sky weights (`TreeFrameInput`).

## Outputs (contract)

- `trees_broadleaf.draw` writes `vis.depth` (loaded, depth test Greater, reversed Z) where trees are, so every later pass sees them.
- `trees_broadleaf.surface` (Rgba16Float, render size): rgb = shade in the material resolve's units (albedo x (S direct + K sky)), a = 1 + the share of the shade that is direct sun (0 where no tree). The resolve multiplies the direct share by `light.sun_vis`. This stands in for `vis.buffer` plus a material id until the material system (ADR 0018) resolves vegetation.
- Placement CPU reference `place::place` (ecology owns the contract; this is its tree class restricted to broadleaf communities, PLACEHOLDER constants listed in `place.rs`).

## Budgets

- GPU: proposed 2.0 ms in the Valley View profile (ADR 0019: 41.7 ms frame, aim 33 ms) at 1920 x 1080 on the RTX 4070 SUPER. The Dive budget (ADR 0017: vegetation 3.0 ms shared by all plant layers) is not claimed yet.
- CPU: cull and bucket per frame (about 37,000 placed trees); placement on a thread when the camera moves 1 km.
- VRAM: archetype library about (see log) MB, instance buffer 4 MB.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| Crown crop green minus red, 95th percentile | Millcreek May hold, 1080p | reduce excess green | 27.5 to 21.2 levels |
| `trees_broadleaf/gpu_p99_ms` | Valley View stand and walk, 4070 SUPER | <= 2.0 | not measured |
| `trees_broadleaf/judge_*` | judge set (bench/judges) on live stills vs riparian cottonwood photos (`$STW_DATA/refs/valley-view/trees/`) | to be set from the first run | not measured |
| `trees_broadleaf/crown_gap_fraction` | archetype side silhouettes vs published crown porosity of deciduous trees in leaf | within 0.05 | not measured |
| `trees_broadleaf/crown_area_err` | rendered crown projected area vs the placement target (ecology `crown_area_contract_err`) | <= 5% | not measured |

## Reference material for evaluation

Public domain and CC photos of Wasatch Front riparian cottonwoods in summer, under `$STW_DATA/refs/valley-view/trees/` (evaluation only, never read by the engine).

## Open questions

1. Riparian tree cover from ecology is 13.5% (Inter-Mountain Basins Montane Riparian, BpS class midpoints), which draws about 14 trees per ha: sparse next to real valley cottonwood galleries. Is the BpS midpoint the right cover for mature gallery forest along perennial creeks?
2. Ecology puts the standpoint itself inside a Gambel oak patch (LANDFIRE BpS 1098 at 3300 S 1300 E), so oak stems 3 to 7 m tall stand 9 to 30 m from the eye. Data says so; the owner's mental picture of the view may not.
3. Cast shadows on the ground: only `lighting.sun`'s screen-space contact term sees trees today; cascades need caster geometry in render-core's pools.

## Log

- 2026-12-11: layer created (trees-broadleaf-0001). Species table, placement through ecology's field, procedural archetypes (5 species x 4 variants x 3 LODs), live pass behind `--trees`.
- 2026-12-14, valley-view-0033, [proposed ADR 0044 and metrics](../../docs/decisions/0044-millcreek-distance.md). At distances where leaves no longer resolve, mix a provisional 22 to 46% woody share into the card response, weighted toward crown interiors. Keep each species’ own bark and leaf colors. The initial 12 to 32% trial gave 24.0. The open growth habit and missing long shadows remain visible at Mill Creek.
