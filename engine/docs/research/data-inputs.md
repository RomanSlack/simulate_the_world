# Data inputs: what the engine reads from disk, and what it says when a file is not whole

Audited 2026-12-24 at swarm tip 40c8a450. On that night one pod rendered for an hour while its data was still arriving; the pictures lacked terrain, trees and rivers and no line said so.

**The rule** (`apps/stw/src/data.rs`):

- Nothing at the path: one `stw: WARNING: the picture lacks ...` line with the path and the command that builds the data, and the frame goes on without it.
- Something at the path that does not open (cut short, still being copied, an old format): an error, and `stw` stops.
- Readers compare the file length with what the header or index promises. No reader hashes a file at start.

"Before" is 40c8a450, read from the code. "Now" is branch `swarm/audit-data`. Paths are under `$STW_DATA`.

## Read by the app

| Data | Reader | Before: missing | Before: cut short or old | What the picture lacks | Now |
|---|---|---|---|---|---|
| `derived/ecology/field/v2/valley/S12..S21.pages` | ecology `CommunityField::load`, app `engine.rs` | folder without any page: stops | **a level that had not arrived was skipped in silence**; a cut file stopped without its name | all broadleaf trees (they read level 21) | stops, names the file |
| `.../wasatch/S12..S20.pages` | same | warning | **missing level: silent**; cut file: warning | conifers, near shrubs, flowers, by distance (each level serves one distance) | missing folder warns, else stops |
| `.../dive/S12..S21.pages` | same | warning | **missing level: silent** | aspen groves east of the valley | same |
| `.../S18.pages`, `S19.pages` | grass `load_field` | message without a command | message, went on | grass communities: steppe everywhere | S19 missing warns, else stops |
| `.../S18.pages` | materials `load_cover` | message | message, went on | sagebrush steppe on the valley floor | clear warning; goes on (grass reads the same file and stops) |
| `derived/water-rivers/bake/v2` | water-rivers `Rivers::open`, app, materials | warning | **`segments.f32` cut at a whole record: silent**; others: warning, went on | rivers, creeks, wetland, green banks | missing warns, else stops |
| `derived/water-lakes/v3/m01, m06, m10` | water-lakes `Region::open`, app `open_region` | message | **a month without `region.json` yet: another month's shoreline, silent**; cut raster: warning, went on | lakes; or the shoreline of another season | no lakes warns; a month more than 2 off warns; a month that does not open stops |
| `derived/geology/rock/v21q` | geology `RockField::open` | warning | warning, went on; `M18.masks` cut in its directory: panic without a path | bare rock, talus, trees on rock | missing warns, else stops |
| `derived/shrubs/cover/v2` | shrubs `ShrubCover::open` (three places) | warning from one of three | warning in debug format | oak thickets, near shrubs; conifers stand in their place | missing warns, else stops |
| `raw/egm2008/geoids/egm2008-2_5.pgm` | planet-shape `global_grid`, terrain `gpu.rs` | **silent**, geoid height 0 | **silent**, same | sea level up to 107 m off: seas drawn as land and the reverse | missing warns, cut short panics with the path |
| `derived/celestial/stars_v8_research.bin`, `milky_way_hpx8_research.f32` | celestial `SkyData::load` | message | message, went on | stars and Milky Way | stars missing warns, else stops |
| `derived/snow-ice/field/v1/<date>` | snow-ice `SnowField::for_instant` | stops, names the command | stopped, without the path | (no picture) | stops with the path |
| `derived/clouds/snapshots/*.stwc` | clouds `Snapshot::read_file` | stops; valley cumulus of the hour: message, default clouds | stopped with "lengths" | (no picture), or another hour's clouds | stops with both lengths |
| same, background of `wasatch-east` | app `load_cloud_snapshot` | message | message, went on | clouds outside the Wasatch | missing warns, else stops |
| `derived/clouds/calibration/*.cal` | clouds `calibrate_cached` | solved again in silence, takes minutes | same | nothing (the result is the same) | says so before it starts |
| `derived/terrain/v*`, `derived/terrain/albedo/*` | terrain `PageStore`, `AlbedoStore` | falls back to an older set | see `swarm/orbit` faac6105 | measured relief, land colour | done by `orbit`, not here |

Read only when a variable names them, and loud already (panic or error): `STW_CANOPY_TILES`, `STW_OLYMPUS_SUBSTRATE`, `STW_SUNDIAL`, `STW_SNOW_EVENT`, and the DEM of the `wasatch-upslope` clouds (`derived/clouds/upslope/n40w112.f32`).

Not files on disk: community, species, ocean and light tables are compiled in. `bench`, examples and tools were only skimmed: their terrain and scene inputs stop with `expect`.

## Things to know

- `ecology/field/v2/valley/index.json` is a copy of the full field's index: its `bytes` and `sha256` do not match the cropped files. Use it only for the list of files. `wasatch/` has no index, so the app asks for the levels it needs (`load_to(dir, 20)`).
- Nothing checks content: a file with the right length and wrong bytes still loads. The hashes in `rivers.json` and the ecology indexes would allow a separate check tool.
- An override variable (`STW_WATER_RIVERS`, `STW_GEOLOGY_ROCK`, `STW_SHRUBS_COVER`, `STW_WATER_LAKES`, `STW_FOREST_FIELD`) that points nowhere counts as missing: a warning, not an error.
- Pods 3 to 6 had no geoid file on 2026-12-25 at 00:25 (`ls` on each). Orbit and coast pictures made there before it is copied have wrong seas (from the code; pictures not compared).

## Adding an input

Compare the length with the header in the layer's reader, put the full path in every error, and load it in the app through `data::optional` with what the picture would lack and the build command. Add a test that cuts a temporary file short.
