# ADR 0130: One autumn for every plant, from satellite phenology

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** ecology (new pass and function), terrain (which albedo set a date uses), trees-conifer stand, shrubs, trees-broadleaf, grass, ground-litter, apps/stw resolve

## Context

Between late August and December the engine showed summer: green cottonwoods and thickets over a 500 m fall albedo, with every deciduous tree dropping its leaves at once on day 305. Autumn has to look the same from a leaf to orbit (AGENTS rule 4), so near plants, thickets, stands and bare terrain need the same days and colours.

Timing was measured instead of assumed: HLS v2.0 at 30 m, 466 scenes over the central Wasatch, 20 July to 25 November of 2019 to 2024, at 271,769 fixed pixels of known plant community, elevation and aspect (`layers/ecology/tools/autumn_phenology.py`, `autumn_curves.py`; result in `layers/ecology/data/autumn_curves.csv`).

| Group | Pixels | Turn day at 2,100 m | Days per km up | South slope | Scatter (MAD, days) |
|---|---|---|---|---|---|
| Aspen | 9,068 | 268.5 | +3.7 | +1.3 | 2.4 |
| Bigtooth maple | 8,930 | 268.6 | -9.0 | +4.2 | 2.3 |
| Gambel oak | 5,534 | 272.3 | -8.1 | +1.0 | 2.3 |
| Mountain streams | 5,364 | 270.5 | -5.1 | +2.2 | 2.6 |
| Valley streams (cottonwood) | 1,328 | 273.9 | -14.0 | +9.5 | 3.9 |
| Grass and low shrubs | 2,923 | 273.6 | -10.0 | +3.4 | 3.0 |

The common belief that higher aspen turns first is not in this sample: the aspen pixels between 2,250 and 3,000 m turn within about 3 days of each other. Low "aspen" cells may still hold some maple, so this is the weakest of the six slopes.

## Decision

1. **One function** (`layers/ecology/shaders/autumn.slang`, CPU twin `src/phenology.rs`): turn day of a plant group at a place, and one plant's colour and share of leaves for the days since its own turn. Plants turn up to 12 days either side of their place. Averaged over plants it reproduces the satellite curves (rms of the summer reflectance: grass 3%, oak 5%, maple 6%, mountain streams 7%, valley streams 9%, aspen 17%; test `stand_mean_follows_hls`).
2. **One pass** `season.surface` writes, per pixel, what the turned and shed share of the canopy shows with the share still in summer colour (`season.canopy`, applied with `autumn_over`), and the ground's factor with the plant group and days since its turn (`season.ground`). Clones of 76 m and clumps of 9.5 m come from integer hashes and blend to the community mean when they fall under the pixel.
3. **Layers apply it after their summer solve**, so nothing they calibrated on June or July changes: stand and shrub crowns blend from their solved summer colour to the measured autumn colour at their own brightness, each on its clone's days; broadleaf trees and near shrubs decide leaf by leaf (`autumn_leaf.slang`); aspen's clone traits (ADR 0113, `season.slang`) shift the same days, and its leaf-out stays its own; rabbitbrush flowers by `rabbitbrush_bloom`; grass raises its cured share by date (dry ground by the greenness of 113 plots, done by mid August; meadows and moist bottoms by mid October, an estimate), and the grove floor browns with it; the resolve multiplies bare terrain and lays fallen leaves.
4. **Days 234 to 335 use the widest 30 m July albedo present (`v6-july`, else `v5-july`) with this autumn on it.** Levels past the pass's reach (cells over 2.4 km) keep the fall composite (`v6-fall`, else `v1`). From day 336 the winter path is unchanged.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A 30 m autumn albedo set per date | Two dates only, no motion through the season, and the stand and shrub solves have no June community table for it |
| Each layer its own season (as aspen's `season.slang` first had) | Colours and days drift apart between near and far |
| A ratio to the community's mean summer colour | Tried and reverted: crowns greener than the mean went grey-green instead of rust |
| Fall dates by accumulated cold | Better across years, needs daily temperature fields; the between-year spread here is within the fit's scatter |

## Consequences

- Any plant layer gets autumn from one texture load or one function call.
- Aspen, maple and birch groves (ADR 0113, `STW_ASPEN=1`) are off by default. Then the stand's own crowns carry the aspen gold: `autumn_aspen_share` finds the broadleaf share of mixed forest from the July albedo. Rabbitbrush flowers only where the sagebrush of shrubs is drawn (`SAGE_ON`, off by default).
- A turned crown that fills a pixel shows half of its leaves' own hue at the satellite canopy's luminance (`autumn_crown`): the satellite's colour is mixed with the soil, shade and evergreens between the crowns. The half is an estimate; luminance, and so the mean brightness, is unchanged.
- Oak and maple share a mapping unit. Inside it maple moves to draws and shaded slopes and oak to spurs and sunny ones, read from the depth image within 60 m; how strongly is an estimate, and across a whole unit the shares need not sum exactly to the table.
- Shrubs keep their own `grass_cured` for the grass in their openings (share of the whole year). Both say fully dry from mid August; between late June and then they still differ.
- Red maple and russet oak leaves are estimates between the measured summer leaf, the measured litter and the canopy means; only aspen gold is a measured leaf.
- The pass adds the community pages up to level 18 to VRAM and one compute pass (cost in the layer README).

## How we would know we were wrong

A dated photograph or a new HLS scene of a known slope whose turned share differs by more than about a week, or a visible step at day 234 or 336.
