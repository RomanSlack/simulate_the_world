# Layer: Wind (`wind`)

**Maturity:** M1 (Specced), with a first live implementation
**Bands:** B1-B5 (this version: B3-B5, the surface wind at plants)
**Depends on:** `planet-shape`, `terrain` (heights), `weather` (mean wind of an event)
**Depended on by:** `plant-motion`, `grass`, `shrubs`, `trees-broadleaf`, `trees-conifer`, `water-lakes` (gusts only), later `sound-wind`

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
| B3 | mean wind times exposure on planet-fixed 150 m cells, a function of the place alone, held out to 2.4 km | terrain heights every 38 m | drawn motion fades from 2.0 to 2.4 km (`wind_drawn`), not the wind |
| B3-B5 | three travelling octaves, cells of 74, 27 and 9 m; the largest drawn out across the wind with a steep front | integer hash | none needed: evaluated at the point |
| B4-B5 | shelter behind upwind ground, 19 m cells within 45 m | terrain heights (ADR 0075) | linear fade |

## Inputs

Mean wind (m/s east, north), meant as the usual 10 m wind and used at every height (plant amplitudes are tuned against that), resolved by the app: `STW_WIND`, else the weather event, else precipitation, else the default breeze (3.2, -2.6). Its integral since the clock's zero. Terrain heights.

## Outputs (contract)

- Rust: `stw_wind::field_rows` builds `FieldRows` (128 rows of 4 floats) once per frame; `Ridges::exposure` and `Heights::field` give the terrain grids, `exposure_at` is the CPU twin of `wind_exposure`.
- Slang: `#include "../../wind/shaders/wind.slang"`, put `float4 wind_field[WIND_ROWS]` in the uniform, call `wind_velocity(rows, p, 0, lag)` with `p` in camera-relative ECEF metres. `wind_pair` gives this frame and the last at about the price of one. `wind_beat` gives oscillations whose phase survives the clock's wrap. Multiply a drawn offset by `wind_drawn(rows, root)` wherever plants stand more than 2 km away.
- Guarantees: the same second shows the same gust in every run, a paused clock gives the same field for this frame and the last, and zero wind returns zero. Within 60 m of a whole parallel gusts fade to the mean, because the map changes there.

## Budgets

No pass of its own. CPU: one uniform (2 KB), about 40 new height samples per 150 m walked and 1,600 after a jump (not timed). GPU cost sits in the plant passes.

## Metrics

| Metric | Scene | Target | Current |
|---|---|---|---|
| Lattice drift between two cameras 90 m apart | unit test | under 0.002 cells | passes |
| Wind at one plant from cameras 0, 600 and 1,900 m away | contract test | under 0.02 m/s | 0.013 m/s; old code 3.15 |
| Sway of a 25 m tree at 1.6 km, before the drawn motion fades from 2.0 km (60 degree lens, 1080 rows) | contract test | p99 under 0.6 pixels | 0.34 |
| Lattice drift when the camera crosses a whole parallel | unit test | under 0.005 cells | passes |
| Gust spread (std over mean), p99 gust | numpy twin of the shader | 0.3 to 0.5, about 2 | 0.34, 2.04 |
| Two runs at the same second, pixels off by more than 8 of 255 | meadow still, TAA off | no more than without this layer | 4.2%, base 4.1% (grass differs between runs with or without wind) |
| Motion on a ridge (wind 1.77 times the mean) and in a hollow (0.40) against exposure off | `experiments.jsonl` 1e1082cf | clearly above and below | +39%, -51% |
| Slow brightness wave of the far meadow | 16 s of wind in 4 s, blurred over 31 px of 480 | clearly above the base | 1.9%, base 0.6% |

## Reference material for evaluation

Papers above. No measured gust series from the valley yet.

## Open questions

- Gust size does not follow the vegetation height.
- The field jumps in the first second of a storm event: the mean wind steps from the breeze to the storm's and its integral changes source. After the storm its last wind persists, so there is no second jump. Easing the mean in is up to `weather`. A mean that drifts must be integrated, never multiplied by the clock.
- The map has a seam at 180 degrees longitude: up to 2.0 m/s jump in the default breeze (contract test, ignored).
- ADR 0075's shelter for grass and shrubs (19 m cells) still fades out within about 45 m of the camera, so close to upwind banks their wind depends on the camera. Same fault as the exposure had, on a smaller scale.
- No height profile: grass at 0.1 m and a crown at 20 m read the same speed. A log profile needs a retune of every plant.
- Snow and rain in the air should read these gusts too. Lakes take the gusts but keep their own mean wind from the climatology, so the two directions can differ.

## Log

- 2026-12-25 (swarm/wind-rule3): exposure no longer fades 225 to 375 m from the camera (hard rule 3; up to 3.1 m/s on steep test hills). The grid grew from 8 by 8 to 36 by 36 cells, packed three to a float, and cells near a cube seam fade by their own place, not by the camera's. Heights now come from level 18, not 21. The map of the gusts got its second-order term, by calculation 0.5 m at 1.9 km. Contract tests pass, whole workspace checked, not seen in a picture and not timed.
- 2026-12-25 (swarm/wind): exposure now scales the crosswind gusts too, and grass trembles in proportion to the wind. Frame-to-frame change against a build without exposure: ridge +39% (was +6%), hollow -51% (was -15%).
- 2026-12-24 (swarm/wind): first version. Largest octave made long across the wind with a steep front (numpy twin: spread 0.33 to 0.34, unchanged). Map per latitude band read per plant, after audit-plants found a 141 km jump at 41 N. One set of hashes now serves two frames: grass pass 1.95 to 1.86 ms, base 1.39 ms (L40S, shared, three side-by-side runs within 0.01 ms). Tree cost not known: the same binary read 1.8 to 7.0 ms on the shared GPU.
