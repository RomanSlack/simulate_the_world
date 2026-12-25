# Layer: Micro plant (`micro-plant`)

**Maturity:** M2 for one grass blade (micro-plant-0002); nothing else yet
**Bands:** B5-B6
**Depends on:** `terrain`, `procgen-core`, `core-coords`, grass's near-vegetation surface (ADR 0101)
**Depended on by:** nothing yet

## Purpose

What a leaf is made of when you look closer than about 10 cm: ribs and veins, hairs, epidermal cells, stomata, wax. Not responsible for the plant's shape and place (`grass`, `flowers`), or for cell interiors.

## What reality looks like

The model is the upper face of a bluebunch wheatgrass leaf (*Pseudoroegneria spicata*).

| Feature | Value used | Source |
|---|---|---|
| blade | 280 x 4.2 mm, 0.17 mm thick | grass layer species table (length); width and thickness are estimates |
| vein spacing | 320 um | estimate |
| long cells | rows 20 um wide, 128 um mean length, markedly sinuous side walls | form: Grass Genera of the World (Watson and Dallwitz), *Festuca* abaxial epidermis; sizes are estimates |
| short cells | cork and silica pairs, mostly over the veins | same source |
| stomata | 42 to 48 um long, dumbbell guard cells, in one row on each flank of a vein | same source gives 39 to 51 um for *Festuca* |
| bulliform cells | smooth and domed, in the furrows | same source (fans in the furrows) |
| hairs | 170 to 380 um, along the ribs | estimate |

*Festuca* stands in for wheatgrass because no measured description of this species' epidermis was found. Both are cool-season grasses with the same cell types; the sizes are **not verified** for wheatgrass.

## Representation per scale band

| Band | Representation | Source | Handoff to next band |
|---|---|---|---|
| B5 (1 m to 1 mm) | ray-marched height field on a bent ribbon, with ribs and hairs | procedural | none needed: one field, detail fades in by pixel footprint |
| B6 (1 mm to 0.12 mm) | the same field with cells, stomata, wax; mesophyll seen by refraction under the clear epidermis | procedural | stops at 0.12 mm (0.08 um per pixel) |

Frames and addresses: ADR 0102.

## Inputs

Terrain height at the blade's root, camera, sun and sky weights.

## Outputs (contract)

Writes the near-vegetation surface (ADR 0101). `Blade::view(distance)` gives the camera pose of the zoom, `Blade::stoma_um` the stoma it ends on.

## Use

`--scene blade-zoom`, or `--stand ... --grass --blade-zoom D0[,D1,SECONDS]` (metres).

## Budgets

- GPU: 1.0 ms proposed. Indicative only (L40S, shared GPU, 1080p, whole zoom): p50 2.3 ms, p99 7.4 ms. That is over the slice; grass, trees and terrain draw little once the leaf fills the view, so the frame may still fit. Not measured on the reference machine.
- VRAM: one uniform buffer.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| blade coordinate round trip | crate test | 5 nm | passes |
| largest view step during the zoom | crate test, 2,000 steps | 2 % of the distance, 0.6 degrees | passes |
| pass group `micro_plant` p99 | `--scene blade-zoom` | 1.0 ms | not measured |

## Reference material for evaluation

`/data/stw/refs/flowers` (outside git), files `leaf_epidermis*` and `grass_leaf_epidermis*`. The grass one is low contrast; a better micrograph is wanted.

## Open questions

- Promote the grass blade nearest the camera to a hero leaf, instead of one extra blade.
- Depth of field: a real macro lens at 1 mm keeps only some 10 um sharp.
- A petal version (conical cells) for `flowers`.

## Log

- 2026-12-24 micro-plant-0002: first zoom, 60 cm to 0.12 mm, one representation. Two of the first 18 stills were black. Suspected a NaN from `pow` of a slightly negative number spreading through TAA; after the guard, none in 68 stills and a 500-frame recording. The cause itself was not confirmed.
- 2026-12-24 micro-plant-0002: two blind reviews, both won by the newer version. Still open: cells too regular, no narrow focus zone, little gloss along the ribs.
- 2026-12-25 tests for ADR 0102, written but never run by cargo (`along`, `to_blade` and the `foot` formula were checked in a separate program: 0 of 316,854 cell indices wrong, unrolling within 1.5e-7, old `foot` wrong for 296 of 3,000 random camera points and the new one for none): `frames_are_orthonormal_and_face_up`, `foot_is_the_nearest_point`, `cell_indices_do_not_depend_on_the_origin` and `unrolling_keeps_small_distances` (the last two run the shader's `along` and `to_blade` through the system C++ compiler). Changed on the way: from below and behind the root, `foot` returned the tip instead of the root. Not testable on the CPU: the fade of detail under two pixels (needs the marched picture), and the seed from the ground cell (`Blade::at` takes the live terrain).
