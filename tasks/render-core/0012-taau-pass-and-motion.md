---
id: render-core-0012
layer: render-core
title: render.taau in render-core (from apps/stw's app.taa), then vis.motion writers
status: claimed
owner: claude-agent-live1
branch: render-core/0012-taau-pass-and-motion
claimed_at: 2026-12-11
depends: [valley-view-0002]
metric: live_flicker d1 on the ground band (flicker.py, apps/stw/scripts/flicker.txt), GPU ms of render.taau
---

## Goal

ADR 0024 (Proposed). valley-view-0002 put temporal anti-aliasing into apps/stw as `app.taa`, a stand-in in the `render.taau` slot: rotation jitter (Halton 2,3, 8 frames), camera-motion reprojection from `vis.depth`, Catmull-Rom history, YCoCg variance clipping. It is on in the live Valley View profile. Grass flicker standing still dropped from 14.3 to 2.2 levels, at 0.12 ms p50. Move it into render-core as the owned `render.taau` pass, and add `vis.motion` for layers whose own motion exceeds about 1 px per frame.

## Work

1. Move `taa_fs` (apps/stw/shaders/app.slang) and `glue::Taa` into render-core as `render.taau`. The history textures become render-core resources; the jitter sequence and the previous view-projection go into `frame.uniforms`.
2. `vis.motion` (Rg16Float, cleared to 0 = camera motion only): render-core creates it, and the TAA pass uses it where it is non-zero. First writer: grass, once plant-motion's wind sway is in.
3. A bench metric `live_flicker` from the replay (offscreen live replay, `stw --headless --input-script`), with d1 and d2 per window (still, turn, walk).
4. Upscaling (`render_scale` < 1) as a follow-up.

## Acceptance

- Same flicker numbers or better than `app.taa` on `flicker.txt` (still d1 <= 2.2, turn <= 20.7, walk <= 13.3 on the 4070 SUPER), no ghosting trails in the replay video, `render.taau` <= 0.3 ms p99 on the reference machine.
- Headless stills and `bench det` unchanged with TAA off.

## Status (2026-12-11, claude-agent-live1)

- Step 1 done: `render.taau` in render-core (`src/taau.rs`, `shaders/taau.slang`); apps/stw's `app.taa` removed. Still identical within run-to-run noise (see ADR 0024 update); tflick in the log below.
- Metric replaced: tflick against a 16-spp truth (`STW_REF_SPP`, `apps/stw/tools/flicker_vs_ref.py`); d1/d2 reward blur.
- Step 2 (`vis.motion`) deferred by agreement with the lead: no measured case (reprojection accurate, controller path clean, sway not the error). The lever for grass is its footprint prefilter (grass-0002).
- Step 3 (`bench live_flicker`) and step 4 (upscaling) open.
