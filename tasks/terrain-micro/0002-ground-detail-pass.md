---
id: terrain-micro-0002
layer: terrain-micro
title: Ground detail pass in the engine (S10 talus and gravel on the real terrain, no cross-fade)
status: done
owner: claude-agent-micro1
branch: terrain-micro/0002-ground-detail-pass
claimed_at: 2026-12-11
depends: [terrain-0003, render-core-0010]
metric: dive/pop_max_resolved (ADR 0010 Amendment 1 pop gate 1e-4) and pass.terrain_micro p99
---

## Goal

Today the live engine draws a smooth 1 m lidar slope down to the ground, and the S17 video swaps to the standalone S10 ground renderer with a 1 s cross-fade at 2.8 m. The owner saw that swap as a pop. Make the ground detail part of the engine: one surface that gains rocks, gravel and sand continuously as the camera descends, on the real terrain under the camera, with no swap.

## Approach (first try, change it if the numbers say so)

1. Write the minimum layer spec (layers/terrain-micro/README.md from layers/_TEMPLATE.md): inputs (terrain surface and normal, later geology and soil), outputs (displaced height, normal, albedo, roughness per pixel), budget (1.5 ms below 10 m per ADR 0017 ground share), scale bands B3 to B5.
2. Port S10's ground (spikes/s10-ground-surface, fast options from S10b, camera-relative heights per S17's finding that absolute heights cause precision stripes at 1 cm to 1 mm) into a crate `stw-terrain-micro` with a GPU pass.
3. The detail is a displacement and material on top of the terrain surface, faded in per octave by its projected size on screen (an octave appears once it is larger than about 1 px and reaches full amplitude by about 4 px), so each octave grows in smoothly instead of switching. Mean height and mean albedo at each octave must equal the coarser level (scale consistency, AGENTS.md rule 4), so the B2 view and the B4 view agree.
4. Measure pops with the ADR 0010 pop gate on resolved frames along `dive-orbit-to-summit` (the 0.2 m end) and S17's descent.

## Acceptance

- Crate in the workspace, clippy -D warnings clean, tests pass (CPU vs GPU height parity within the S2 tolerance).
- Pop gate: max frame-to-frame change attributable to detail switching below 1e-4 on resolved frames, or the measured value reported.
- `pass.terrain_micro` p99 on the L40S reported; target 1.5 ms at 1080p at the ground.
- Integration note for apps/stw in the README log (do not edit apps/stw; the render-core-0011 agent owns it).
- Before/after stills in the gallery, labelled.

## Result (2026-12-11, claude-agent-micro1)

- Crate `stw-terrain-micro` in the workspace, pass `terrain_micro.detail`; clippy clean, tests pass (6 CPU, 1 GPU parity: max |dh| 0.5 um vs 0.37 mm).
- Pop gate (measured, fails): p99 1.28e-2 over 95 frames of `dive-orbit-to-summit` 3400-5300 (median 6.5e-3 at 10-56 m, 1.1e-4 under 0.3 m). A 1 s cross-fade scores 4 to 7e-2 per frame on the same frames. S17's descent not run.
- `pass.terrain_micro` p99 below 10 m: 4.72 ms on the L40S (target 1.5 ms, fails).
- Spec, metrics, integration note: `layers/terrain-micro/README.md`. Follow-up: terrain-micro-0003.

## Lead decision (2026-12-11)

Merged with the pop gate (p99 1.28e-2 vs 1e-4) and budget (4.72 ms vs 1.5 ms) failing: the crate is additive and not wired into apps/stw, so the Dive does not regress. Next is terrain-micro-0003 (prefiltered sub-pixel grains), which attacks both numbers at once. The ADR 0010 pop gate stays as written for now; amend only if 0003 shows statistical shading cannot reach it. Grid-per-region layout vs ADR 0009 is a known debt, recorded in the README.
