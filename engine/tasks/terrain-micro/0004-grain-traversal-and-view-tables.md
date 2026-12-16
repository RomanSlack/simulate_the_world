---
id: terrain-micro-0004
layer: terrain-micro
title: Ground detail cost to 1.5 ms (grid traversal) and grazing-view brightness bias
status: open
owner:
branch: terrain-micro/0004-traversal-view-tables   # unmerged partial work (part 1), continue from it
claimed_at:
depends: [terrain-micro-0003]
metric: pass.terrain_micro p99 below 10 m on the 4070 SUPER (12.0 ms today, L40S 4.95) and block-mean luma bias at 1 to 12 m (+6.9 to +18 levels today)
---

## Goal

terrain-micro-0003 passed the pop gate (9.6e-7 vs 1e-4) and is in apps/stw behind `--micro`, but costs p99 4.95 ms on the L40S and 12.0 ms on the 4070 SUPER below 10 m (budget 1.5), latency bound on 11 to 70 grain lookups per pixel; and grazing views render 4 to 6% brighter than the base because the prefiltered tables are area averages, not averages over what view rays hit.

1. Cost: walk the grid cells the ray crosses and intersect each grain analytically instead of fixed steps; then half-resolution marching with depth-aware upsample if needed; the step cap of 8 (saves 1.2 ms under 0.1 m) once silhouettes are checked. If 1.5 ms is out of reach, measure the best and write the ADR 0017 amendment proposal.
2. Bias: view-angle-binned tables (visible-fraction weighted albedo and sun factor), so block-mean bias is under 2 levels from 56 m to 1 m.
3. Then flip `--micro` on by default if both budget and pop gate hold on the 4070 SUPER.

## Acceptance

- p99 per distance band on both GPUs; pop gate still under 1e-4; bias table; live-engine descent recording; orbit_shots_check passes; stills along the whole Dive unchanged above 100 m.

## Progress (2026-12-11, claude-agent-micro3, cut short by a session reset)

Released to `open`. Partial work is committed on branch `terrain-micro/0004-traversal-view-tables` (not merged): continue from it.

Done (part 1, primary ray only):
- Grid traversal with per-grain Newton intersection in `shaders/micro.slang` (`grain_shape_g`, `trace`), on by default via `FrameOpts::trace` (`STW_MICRO_TRACE=0` in the harness gives the 0003 march). Layer README step 5 describes it.
- L40S, frames 3400-5300, exclusive lock, 2,415 to 2,520 MHz: p99 below 10 m **2.61 ms** (old march in the same run 4.92). By D: 10-100 m 2.54, 3-10 m 2.61, 1-3 m 2.45, 0.3-1 m 2.60, 0.1-0.3 m 2.63, under 0.1 m 2.30.
- Pop check at frames 3520, 3610, 3700: 0 pixels over 2 levels. Stills 4000 and 4700 look right (gallery 894).

Not done, in order:
1. Full pop gate (95 frames) and 4070 SUPER timing of the traversal (exclusive lock, clock log). The 4070 SUPER has been about 2.5x the L40S, so expect about 6 to 7 ms.
2. Shadows by the same traversal: any-hit, skipping the hit grain (Newton from tau = 0 would hit the grain the ray starts on). Shadows cost 0.8 to 1.2 ms. Move the CPU twin's `sun_visibility` to the same algorithm so the `Sun_l` tables match.
3. CPU twin of `trace` in `ground.rs` and a parity test of first hits (GPU vs CPU) next to `gpu_matches_cpu_twin`. The unit tests and `gpu_parity` were not rerun on this branch; only the harness and clippy ran.
4. Find where the remaining 2.3 to 2.6 ms goes (harness `cost` mode: its counters now mean candidate grains, Newton steps, shadow evaluations). Then half-resolution marching with depth-aware upsample. If 1.5 ms is still out of reach, write the ADR 0017 amendment proposal.
5. View-binned tables (part 2): per level, view elevation bins (denser near grazing, e.g. el = 90 deg x ((i + 0.5) / 8)^2), view-weighted albedo and sky means, and sun means binned by sun elevation and sun-view azimuth (0 to 180 deg, 5 bins), all from first hits of parallel rays through the CPU `trace`. Per-octave first hits can be shared across levels, so it is one traversal per octave per ray. Normalize each pixel by its bins (trilinear). Target: block-mean bias under 2 levels from 56 m to 1 m.
6. Then `--micro` on by default if budget and pop gate hold on the 4070 SUPER; live-engine stills and descent recording, `orbit_shots_check.py`.
