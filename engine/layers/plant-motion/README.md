# Layer: Plant motion (`plant-motion`)

**Maturity:** M1 (Specced), with a first live implementation
**Bands:** B2-B5 (this version: B3-B5)
**Depends on:** `wind`
**Depended on by:** `grass`, `shrubs`, `trees-broadleaf`, `trees-conifer`

## Purpose

How grass, stems, branches and leaves move in a given wind. It owns shader functions that return offsets, not a pass. The wind belongs to `wind`; the plants' shape belongs to their layers.

## What reality looks like

- Trees sway at their own frequency, which rises linearly with stem diameter over height squared (602 trees of eight species). Internal damping ratios are usually under 0.05 ([Moore and Maguire 2004](https://link.springer.com/doi/10.1007/s00468-003-0295-6)).
- Poplar leaves flutter at about 3 to 5 Hz ([PMC5234829](https://pmc.ncbi.nlm.nih.gov/articles/PMC5234829) and related studies found in the same search; the primary field data are not checked). The flattened stalk lets them move in light air. In a whole-tree wind tunnel, leaf flutter dominated in light wind and branch motion in strong wind.
- Conifer stems are stiff low down; the tip carries most of the motion.

## Representation per scale band

| Band | Representation | Handoff |
|---|---|---|
| B3 | stand crowns lean with the mean stem (`stand_sway`) | same bend as the mesh, without its sway |
| B4 | stem bend plus sway, branches in patches of the crown (`tree_sway`) | same function for all mesh levels and shadows |
| B5 | leaf cards rock, leaves tremble one by one (`leaf_flutter`); grass blades bend from the root | leaf motion fades with the leaf mask |

## Outputs (contract)

`shaders/sway.slang`: `tree_sway`, `stand_sway`, `leaf_flutter`, `honami` (gust brightness of grass), and `object_motion` for `vis.motion`. Offsets are zero at the root and in still air. Use the same call for the camera and the shadow, and call it with `prev = 1` for the last frame.

With `STW_PLANT_OSC=1` (ADR 0191, Proposed) the same calls answer as damped oscillators: `osc_air` is the wind as a plant of a given natural frequency has answered it (each eddy size at its own gain and lag), `ring` and `ring_size` the swinging at that frequency, `leaf_tremble` leaves with an onset speed, `tree_sway_pair` the sway of this frame and the last. Wood, leaves and shadow casters of one plant must use the same call.

## Budgets

Inside the plant passes. Costs in the log.

## Metrics

| Metric | Scene | Target | Current |
|---|---|---|---|
| Shimmer against a reference of six averaged runs | `wind/tools/clip.sh` cottonwood, fov 8, wind 5,-3, 1 s | lower with `vis.motion` than without | 12.5 with, 13.3 without (error 14.4, 15.4). Meadow: 4.5, 4.8 (error 6.9, 7.0) |
| Sway frequency of a 20 m stem | equation | 0.2 to 0.3 Hz | 0.21 to 0.27 |
| Root displacement | equation | 0 | 0 |
| Closed form against the integrated oscillator, rms | `tools/oscillator_check.py`, 5 plants at 2, 5, 10 m/s | within 10% | within 4% |
| Correlation of its forced part with the truth | same | none set | 0.68 (conifer, 10 m/s) to 0.93 |

## Open questions

- Stiffness and amplitudes are chosen by eye. Frequency uses height alone because the meshes do not publish stem diameter.
- Shrub crowns do not write `vis.motion`.
- With `STW_PLANT_OSC` the first swing after a gust has the right size but a hashed phase, and the dampings and frequencies of limbs, shrubs and grass are chosen, not measured.
- Grass in wind is still softer than calm grass, with motion vectors too: thin translucent blades cross and one pixel holds one vector.

## Log

- 2026-12-24 (swarm/wind): first version, in grass, shrubs, broadleaf and conifers. Frame-to-frame change in the grove (fov 8, wind 5,-3): 1.24 to 4.86 grey levels; meadow 1.90 to 5.57, calm 0.63. Pixels that reverse in a frame rise too (meadow 0.15 to 2.02%), part of it real blade motion.
- 2026-12-25 (swarm/wind-b2): plants as damped oscillators behind `STW_PLANT_OSC=1`, off by default, in grass, near shrubs, broadleaf trees and conifers (ADR 0191). Near shrubs gain boughs that swing one by one and leaves that turn on their stalks; without the switch a whole bush still slides as one picture. All shaders compile and the numpy check holds, but the app was never built with it: no engine clip, no blind verdict, no timing. What the clips of the old motion show (wind 6,-4, RTX PRO 4500): no gust front to be seen crossing the meadow, near blades smeared, a frozen crown sliding in the oak.
