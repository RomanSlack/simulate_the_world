---
id: render-core-0010
layer: render-core
title: Dive app integration round 1, terrain GPU selection, near-ground fix, atmosphere aerial perspective and sky light
status: claimed
owner: claude-agent-skeleton2
branch: render-core/0010-dive-integration-1
claimed_at: 2026-12-11
depends: [render-core-0009, terrain-0003, atmosphere-0005, atmosphere-0007]
metric: dive/frame_ms_p99 on the golden path (reference machine)
---

## Goal

Plug today's merged work into `apps/stw` so the live Dive improves:

1. Replace the app's async CPU terrain selection with terrain-0003's GPU selection (`layers/terrain/src/gpu_select.rs`). This should remove the 15.9 ms p99 frame and the 15 to 32 frame detail lag.
2. Fix the near-ground bug: on `bench/paths/dive-orbit-to-summit.path.toml` the near ground vanishes within about 0.7 m of the surface (near plane or finest-LOD residency).
3. Replace the app's constant sky colour, ambient and haze with atmosphere-0005 aerial perspective and atmosphere-0007 sun radiance and SH9 sky irradiance (fill the `atmosphere.aerial` slot).
4. Golden path: add `planet = "wgs84"` and a ground-level end to a copy or to make_paths.py output, without breaking bench's pinned hashes (coordinate with bench README).

## Acceptance

1. Frame p99 on the golden path at or under 10 ms on the reference machine (lead schedules the run), terrain CPU p99 reported.
2. No vanishing ground down to 2 cm on dive-orbit-to-summit; no holes.
3. Haze and sky light visible and matching the atmosphere layer's tests; pass timings within budget.
4. Before/after stills and a short recording in the gallery; README and experiments log updated.
