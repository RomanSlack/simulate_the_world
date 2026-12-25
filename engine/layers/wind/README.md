# Layer: Wind (`wind`)

**Maturity:** M1 (Specced), with a first live implementation
**Bands:** B1-B5 (this version: B3-B5, the surface wind at plants)
**Depends on:** `planet-shape`, `terrain` (heights), `weather` (mean wind of an event)
**Depended on by:** `plant-motion`, `grass`, `shrubs`, `trees-broadleaf`, `trees-conifer`, later `water-lakes`, `sound-wind`

## Purpose

The wind near the ground: its mean, its gusts and how the terrain shapes both, as a pure function of position, world clock and seed. How a plant answers belongs to `plant-motion`. Cloud-level winds belong to `clouds`, and lake wind climatology to `water-lakes` for now.

## What reality looks like

- Gusts over vegetation are organised eddies, not white noise. Their spacing along the wind is about 8.1 times the shear length at the canopy top ([Raupach, Finnigan and Brunet 1996](https://dx.doi.org/10.1007/BF00120941)), and they travel faster than the wind at the canopy top, about 1.8 times according to that work as cited in [arXiv 1601.07960](https://arxiv.org/pdf/1601.07960).
- Seen on grass they are the pale waves called honami.
- Over a low hill the wind speeds up at the crest by roughly twice the hill's height over its half length (Jackson and Hunt 1975).

## Representation per scale band

| Band | Representation | Source | Handoff |
|---|---|---|---|
| B1-B2 | none yet | | |
| B3 | mean wind times exposure on 150 m cells within 350 m, 1 beyond | terrain heights | linear fade over one cell |
| B3-B5 | three travelling octaves, cells of 74, 27 and 9 m; the largest drawn out across the wind with a steep front | integer hash | none needed: evaluated at the point |
| B4-B5 | shelter behind upwind ground, 19 m cells within 45 m | terrain heights (ADR 0075) | linear fade |

## Inputs

Mean wind (m/s east, north) resolved by the app: `STW_WIND`, else the weather event, else precipitation, else the default breeze (3.2, -2.6). Its integral since the clock's zero. Terrain heights.

## Outputs (contract)

- Rust: `stw_wind::field_rows` builds `FieldRows` (27 rows of 4 floats) once per frame; `Heights::exposure` and `Heights::field` give the terrain grids.
- Slang: `#include "../../wind/shaders/wind.slang"`, put `float4 wind_field[WIND_ROWS]` in the uniform, call `wind_velocity(rows, p, 0, lag)` with `p` in camera-relative ECEF metres. Pass 1 for the last frame. `wind_beat` gives oscillations whose phase survives the clock's wrap.
- Guarantees: the same second shows the same gust in every run, a paused clock moves nothing, and zero wind returns zero.

## Budgets

No pass of its own. CPU: one uniform and at most 16 new height samples per 150 m walked. GPU cost sits in the plant passes.

## Metrics

| Metric | Scene | Target | Current |
|---|---|---|---|
| Lattice drift between two cameras 90 m apart | unit test | under 0.002 cells | passes |
| Gust spread (std over mean), p99 gust | numpy twin of the shader | 0.3 to 0.5, about 2 | 0.34, 2.04 |
| Paused-clock difference | two stills, same second | 0 | see log |

## Reference material for evaluation

Papers above. No measured gust series from the valley yet.

## Open questions

- The mean is uniform beyond 350 m, and gust size does not follow the vegetation height.
- Lakes, snow and rain should read these gusts too.

## Log

