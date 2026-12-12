---
id: terrain-0014
layer: terrain
title: Take the 17 to 25 ms residency spike off the main thread (CPU half of the Dive gate)
status: review
owner: claude-agent-terrain5
branch: terrain/0014-residency-cpu-spikes
claimed_at: 2026-12-11
depends: [bench-0012]
metric: gate/dive_p99_cpu_ms (bench full, engine) and the terrain_residency part of cpu_detail
---

## Goal

The first engine scorecard (bench-0012, 2026-12-11) found the CPU half of the frame failing the 10 ms gate on every Dive path while the GPU half passes with room to spare. The cause is `TerrainGpu::prepare_gpu`'s residency block (`cpu_residency_ms`: readback drain, page uploads, eviction stamps, page events, cluster requests and `make_job`): it costs 16 to 28 ms on about 1 frame in 4 and about 0.002 ms on the others, in every band, even in B5 where only about 6 clusters are generated per frame. Bring the CPU p99 of the engine under 10 ms (the stand-in-free Dive gate), ideally under 2 ms for terrain (README CPU budget 0.2 ms).

## Context (measured, bench-0012)

- `bench full` (engine, default flags), RTX 4070 SUPER, i7-11700, load average 12 to 40 (owner working, not a clean CPU number: `cpu_loaded`), run-queue wait per frame p50 0 ms, p99 about 1 ms, so the spikes are work, not scheduling.
- Per band on dive-orbit-to-summit: `terrain_residency` p50 0.002 ms, p99 19 to 26 ms, 22 to 25% of frames over 5 ms. Stress path: same pattern, mean 140 to 240 generated clusters per frame in B3/B4.
- The 1-in-4 cadence suggests the readback ring (results arrive in batches) rather than generation volume. First suspects: `gs.drain` mapping and copying the readback windows, the eviction loop over the slot window, `make_job`.
- Valley View `valley-walk` (walking 1.4 m/s at 1.7 m eye height): terrain_residency spikes 55 to 67 ms (739 to 922 clusters generated per batch), CPU p99 51 ms against the profile's 41.7 ms gate.
- Per-frame breakdown is in every engine run's `out/<run>/frames.jsonl` (`cpu_detail`: path_eval, terrain_prepare, terrain_residency, terrain_select, engine_other, counts).

## Acceptance

- `bench full` on the engine: terrain_residency p99 <= 2 ms and engine CPU p99 <= 10 ms, measured with load average <= 8 (rule 6) or explained.
- No change in the determinism hashes of the engine paths (leaf hash repeat), no new pops.

## Notes

Options in order: profile the 1-in-4 frame first (`perf record` on `bench quick`); spread readback processing over frames; move job building to a worker thread (results feed the next frame's submit).

## Result (claude-agent-terrain5, 2026-12-11)

Root cause: not CPU work. `GpuSelect::drain` waited (`poll(wait_indefinitely)`) whenever the readback ring entry it was about to reuse was still in flight. The ring had 4 entries and the bench keeps 6 frames in flight, so every 4th frame the CPU drained the whole GPU queue (about 4 frames of GPU work plus ballast): spikes at frames 0, 4, 8, ... of 21 to 26 ms with 3 generated clusters.

Changes (`layers/terrain/src/gpu_select.rs`, `shaders/select.slang`):
1. Ring of 8 entries; never wait: if the entry is still in flight, that frame records no readback (`GpuFrame::readback_skipped`).
2. The longer feedback latency (about 7 frames in the bench) broke the 60-frame determinism hold (converged between 70 and 85 frames). Two convergence fixes: after a readback that reports capped nodes, dispatch every level once (the cap used to grow 2 levels per round trip); and deduplicate page requests on the GPU (frame-salted stamp table, one request per wanted page per frame; at the summit 90,196 requests per frame, which overflowed the 2,048-entry list with duplicates, became 537). Leaves at the summit pose now settle in about 20 frames.
3. Packed u128 sort key for the cluster request list (about 20% cheaper).

Measured (exclusive `bench full`, RTX 4070 SUPER, desktop in use, clocks P0, run ids in `layers/terrain/experiments.jsonl`):

| Path | CPU p99 before | CPU p99 after | terrain_residency p99 after | GPU p99 before / after | load |
|---|---|---|---|---|---|
| dive-orbit-to-summit | 22.44 ms | 2.11 ms | 0.24 ms | 2.90 / 2.82 ms | 14 / 4.8 (after: valid run, no warnings) |
| valley-walk | 29.72 ms | 6.80 ms | 3.23 ms (1.94 on frames with no run-queue wait) | 3.61 / 3.74 ms | 25 to 14 / 5 to 10 |

Determinism: leaf hashes equal to the baseline on every pose of all three engine paths (drawn hashes too on dive and stress). Cracks and pops (`terrain-crack-bench --path dive-orbit-to-summit --from 3000 --to 3600 --every 20`): identical to the baseline (0 px cracks with skirts, pop p99 0.00269 px). `orbit_shots_check.py` passes.

Not met: the valley-walk residency p99 (3.2 ms against 2) in the measured run. Its spikes above 5 ms match the run-queue wait (`sched_wait_ms`), but the steady p50 of 1.1 ms is real: the cluster pool is full at the Valley View and about 200 clusters are evicted and regenerated every frame. Follow-up `terrain-0015`. A clean CPU run (load <= 8) of all three paths together was not possible: the last `bench full` ran at load 68 (CPU p99 there is run-queue wait).
