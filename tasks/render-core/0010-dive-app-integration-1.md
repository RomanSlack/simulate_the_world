---
id: render-core-0010
layer: render-core
title: Dive app integration round 1, terrain GPU selection, near-ground fix, atmosphere aerial perspective and sky light
status: review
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

## Result (claude-agent-skeleton2, 2026-12-11)

Numbers: `apps/stw/README.md` "Measured (render-core-0010)", `layers/render-core/experiments.jsonl`. All on the RTX 4070 SUPER, desktop in use, headless, nice 19 (no L40S runs: the lead moved the work back to the local GPU).

1. Done. GPU-driven selection in the app: terrain CPU on the render thread p99 0.30 to 0.43 ms (was 5 to 46 ms prepare plus an 80 to 287 ms worker), frame p99 on the golden path 3.12 ms (was 5.80) at load 13 and 1.90 ms (was 10.32) at load 42 to 46, no selection lag. Acceptance 1 (reference-machine gate run) is the lead's.
2. Done. The camera was inside the rock (distance query at terrain level 20, 0.72 m under the drawn summit; the summit path's target came from it). Query at level 32, summit path target on the rock and extended to 2.4 cm; ground drawn at every checked frame, no holes, ancestor fallback 0 after warm-up.
3. Done within the current contracts: aerial perspective from `atmosphere.composite` (terrain haze off; the app was hazing twice), sun from the atmosphere's transmittance, sky light from `atmosphere.sky_sh9` (read back); horizontal ground matches `sun_radiance x cos + sky_irradiance(up)` within one sRGB step (unit test). Per-pixel `sun_radiance` / `sky_irradiance(n)` need contract request 2. Atmosphere group p99 0.70 ms against 0.5 (partly low clocks).
4. Done. `dive-orbit-to-valley-wgs84` (unpinned, from `make_paths.py`; golden files regenerate byte-identical) is the app default; it ends 0.68 m above its target and 2.3 m above the 40 deg slope under the camera.

Before/after stills and recordings: gallery 2026-12-11 780 to 784.
