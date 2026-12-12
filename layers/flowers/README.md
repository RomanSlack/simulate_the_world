# Layer: Flowers (`flowers`)

**Maturity:** M1 (Specced) with a first engine prototype (flowers-0002, drawn by the grass herb pass behind `--grass`)
**Bands:** B3-B6 (valley floor, benches and meadows, from the far field to a single flower head)
**Depends on:** `grass` (herb-layer placement and drawing, see Outputs), `ecology` (community field, ESD composition), `apps/stw` world clock (ADR 0039, the date)
**Depended on by:** `grass` (forb table, bloom state, aggregate forb reflectance), later `fauna-insects`, `plant-motion`

## Purpose

What a forb (a broad-leaved herb, most of the wildflowers) is in the Salt Lake valley, on the foothill benches and in the Wasatch meadows: species, sizes, leaf, petal, flower-centre and seed-head reflectance, bloom and leaf drying by date and elevation, which forbs grow in which herb habitat and in what share, and the forbs' part of the herb layer's aggregate colour. It is **not** responsible for placing or rasterising plants: the herb layer is one layer of plants competing for one patch of ground, so `grass` places forbs on its clump lattice next to the grasses and draws them with its blade machinery plus the head geometry in its shader (Outputs). Woody plants (sagebrush, rabbitbrush, oak) are `shrubs`.

## What reality looks like

Owner request (2026-12-12): late-June valley and bench vegetation is a patchy mix of cured cheatgrass, bunchgrasses, bare soil and crust, with forbs such as arrowleaf balsamroot (May to June), mule's ears, lupine, globemallow and sunflower; higher up, mountain meadows dense with forbs in July.

### Composition

Forbs are 8 to 15 % of herb production in the ESDs behind ecology's communities (`layers/ecology/data/composition.csv`, `ssurgo_esd` rows, stratum sums): Montane Sagebrush Steppe forb 0.100 of total vs graminoid 0.551; Gambel oak shrubland 0.108 vs 0.440; Subalpine-Montane Mesic Meadow 0.129 vs 0.560; Montane-Subalpine Grassland 0.150 vs 0.442. Arrowleaf balsamroot (BASA3) is the largest named forb on the benches (0.025 to 0.031); most forb production is "2FP other perennial forbs", so the split among the named species below beyond balsamroot is UNVERIFIED.

| Habitat (grass profile) | Forb share of herb plants | Forbs (share of forb plants) |
|---|---|---|
| Steppe bench (profile 0) | 0.10 | balsamroot 0.35, Munro's globemallow 0.25, yellow salsify 0.20, western yarrow 0.20 |
| Wet bottom (profile 1) | 0.08 | common sunflower 0.35, yarrow 0.35, salsify 0.15, globemallow 0.15 |
| Saline flat (profile 2) | 0.04 | globemallow 0.45, sunflower 0.35, salsify 0.10, yarrow 0.10 |
| Oak understory (profile 3) | 0.13 | balsamroot 0.30, mule's ears 0.25, silvery lupine 0.25, yarrow 0.20 |
| Montane meadow (no grass profile yet) | 0.25 | mule's ears 0.25, lupine 0.30, sticky geranium 0.25, yarrow 0.20 |

### Species (table `src/lib.rs`)

| Species (code) | Height, stems (m) | Leaves | Head | Bloom at 1,500 m (day of year) | Late June at the bench |
|---|---|---|---|---|---|
| Arrowleaf balsamroot (BASA3) | 0.45 | 12 basal, 0.30 x 0.11 m, silvery-hairy | disc 8 cm, 13 yellow rays | 110 to 165, peak 122 to 148 (late April to mid June) | gone to seed, leaves drying |
| Mule's ears (WYAM) | 0.55 | 10, 0.35 x 0.10 m, glossy green | disc 9 cm, yellow | 140 to 190 | in flower above 1,800 m |
| Silvery lupine (LUAR3) | 0.50 | palmate, silvery | blue-violet raceme 14 cm | 150 to 205 | in flower |
| Munro's globemallow (SPMU2) | 0.45 | grey-green, hairy | orange cups along the stem | 130 to 215 | in flower |
| Yellow salsify (TRDU) | 0.60 | grass-like | yellow head 8 cm; seed head a pale globe 7 to 10 cm | 130 to 190 | seed globes and some flowers |
| Western yarrow (ACMI2) | 0.45 | finely divided | white flat cluster 7 cm | 150 to 240 | in flower |
| Common sunflower (HEAN3) | 1.20 | broad, rough | disc 11 cm, yellow rays, dark centre | 175 to 275 | first flowers |
| Sticky geranium (GEVI2) | 0.45 | palmately lobed | pink-magenta cup 3.5 cm | 150 to 225 | in flower (meadows) |

Sizes and bloom windows are from general flora knowledge (USDA PLANTS profiles and Plant Guides, Intermountain Flora) and were **not** re-checked against each source in this session: UNVERIFIED until flowers-0003 cites each row. Bloom shifts by 3.3 days per 100 m of elevation (Hopkins' bioclimatic law, about 4 days per 400 ft; Hopkins 1918, USDA Misc. Pub. 280), so mule's ears and lupine bloom in July in the meadows.

The dated bench photos (Reference material) confirm the late-June state at the bench: balsamroot leaves present with no heads (h005, 18 June), purple-red curing cheatgrass bands on the Ensign Peak slopes (h049, h050, 8 June), yellow forbs in bloom on the Parleys slopes on 21 May (h035).

### Colour

Linear Rec.709 band values (about 450 / 550 / 650 nm read as B / G / R). Yellow composite rays 0.68 / 0.50 / 0.04 (yellow petals absorb strongly below 500 nm and reflect about 0.5 to 0.7 above 550 nm: the shape of yellow-flower spectra in the Floral Reflectance Database, Arnold et al. 2010, PLoS ONE 5(12) e14287; hand band-averages, UNVERIFIED per species). Blue-violet lupine 0.17 / 0.09 / 0.38, orange globemallow 0.62 / 0.19 / 0.045, white yarrow 0.68 / 0.67 / 0.60, pink geranium 0.43 / 0.16 / 0.36 (same basis). Silvery-hairy leaves 0.105 / 0.14 / 0.095 (brighter and greyer than green leaves 0.06 / 0.11 / 0.05: leaf hairs raise visible reflectance). Dry leaves 0.30 / 0.24 / 0.13. Open task: integrate these from FReD and EcoSIS spectra (flowers-0003).

## Representation per scale band

| Distance | Representation | Hand-off |
|---|---|---|
| 0-90 m (grass buckets 0-3) | explicit plants in the grass herb pass: broad ovate leaves (ribbons, `sin(pi t^0.75)` width), stems, and heads: flat heads (a square at the stem tip facing up and east, cut to a disc with ray florets, centre by area share) for composites, cups and umbels, racemes as the widened top of the stem; per stem a hash picks flower, seed head or bud by today's shares | heads are kept at the footprint floor (0.75 px) with alpha by true area share, so their mean colour holds while they shrink |
| 60 m to 8.5 km (grass canopy) | forb share of the residual clumps (planet-fixed forb patch field, same integer field as placement, prefiltered) mixes the forb plant colour into the clump colour, and flower heads on top as a Boolean cover 1 - exp(-lambda f A_head) of today's head area | explicit clumps fade by hash 60 to 90 m, the canopy takes over with the same means (rule 4); measured by the distance sweep (grass `tools/handoff.py`) |

## Inputs

- Date: day of year of the world clock (ADR 0039) through `GrassFrame::day_of_year`; elevation: the grass anchor's ground height.
- Habitat: the grass profile the ecology community maps to.

## Outputs (contract)

Rust (`stw_flowers`): `FORBS` (species table), `Habitat`, `forb_set(habitat) -> (forb share of herb plants, [(code, share); 4])`, `state(forb, doy, elev_m) -> State { up, bloom, seed, bud, leaf_dry, leaf }`, `head_mean(forb, state) -> (head reflectance, head area per plant)`, `REF_ELEV_M`, `DAYS_PER_100M`. The grass layer packs each forb into its GPU species table after the grasses (`stw_grass::species::FORB_BASE`, fields `bloom`, `disc`, `seed`, `count.w` = 1 | head code << 4) and owns the shader code that draws them. Moving the drawing into this crate (its own pass) would need a placement contract from grass or ecology (ADR).

## Budgets

Proposed slice: 0.3 ms of the Valley View profile (ADR 0019) on the RTX 4070 SUPER at the owner view, inside or next to grass's 2.75 ms. Forbs are about 10 % of herb clumps with fewer, broader elements than a grass clump, so the cost is mostly the extra heads; see Metrics for the measured cost.

## Metrics

| Metric | Scene | Target | Current |
|---|---|---|---|
| flower pixel share and colour classes in the ground band (`layers/grass/tools/herb_stats.py`) | owner view, May and late June | within the dated photos' range (h050: 0.085 at 8 June) | see Log |
| hand-off: CIELAB of one ground patch at 40, 75, 110 m (`layers/grass/tools/handoff.py`) | distance sweep `herb_shots.sh s40 s75 s110` | max dE < 3 | see grass README |
| bloom state vs dated photos (data test) | `cargo test -p stw-flowers` | balsamroot in flower 10 May, seed by 25 June at 1,500 m; dormant in January | passes |
| GPU cost of forbs | owner view, L40S and 4070 SUPER | < 0.3 ms | see Log |

## Reference material for evaluation

`$STW_DATA/refs/valley-view/herb/` (manifest.jsonl with licences, authors and the band each photo is scored on): Ensign Peak benches 8 and 9 June 2024 (CC0), Salt Lake foothill ground with balsamroot 18 June (Andrey Zharkikh, CC BY 2.0), Parleys Canyon slopes 21 May 2020 (Grant Handy, CC BY-SA 4.0), Antelope Island grassland 19 May 2018 (CC0). Evaluation only; the engine never reads them. `cand/` holds the 86 Commons candidates screened.

## Open questions

- Montane meadows need a grass profile of their own (the ecology texture holds 4 profiles in RGBA8); today the meadow forb set is defined but unused.
- Bloom is evaluated at the camera's elevation for the whole view; far benches at other elevations bloom at the camera's date offset.
- Cite each species row (flowers-0003); integrate petal colours from spectra.
- Heliotropism and wind motion of heads (`plant-motion`).

## Log

- 2026-12-12 (flowers-0002, claude-agent-herb1): crate created; species table, bloom by date and elevation, habitat forb sets from ESD shares; drawn by the grass herb pass (see grass README log for scores).
