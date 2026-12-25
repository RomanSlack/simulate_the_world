---
id: micro-plant-0003
layer: micro-plant
title: The hero leaf writes vis.motion (0) over the grass it covers
status: open
owner:
branch:
claimed_at:
depends: []
metric: edge of the leaf in `--scene blade-zoom` with wind, against `STW_TAA_MOTION=0`
---

## Goal

TAA treats the hero leaf as what it is, still, also where it stands in front of moving grass.

## Context

`micro_plant.blade` (`src/lib.rs`, `TARGETS`) draws after grass and flowers into `vis.depth`, `app.surface_ldr` and `grass.surface`, but not into `vis.motion` (render-core README, "Rules for `vis.motion`"). Where a blade of grass was drawn first, its motion stays in the pixel, and `render.taau` moves the leaf's history by it: blur or a trail on the leaf when the wind blows. Read from the code, not seen in a picture yet.

## Work

1. `TARGETS`: add `ColorTarget { id: MOTION, clear: None }` from `stw_render_core::taau`.
2. Pipeline: a third target of `MOTION_FORMAT`, no blending.
3. `shaders/micro_plant.slang`, `Targets`: `float2 motion : SV_Target2`, set to 0. When the leaf gets wind, use `object_motion` from plant-motion's `sway.slang`.

## Acceptance

- Two stills of `--scene blade-zoom` in wind, before and after at the same time and pose: leaf no blurrier, no trail at its edge; or a line in `experiments.jsonl` saying that no difference was measurable.
- Still air: picture unchanged.
