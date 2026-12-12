---
id: terrain-0014
layer: terrain
title: Take the 17 to 25 ms residency spike off the main thread (CPU half of the Dive gate)
status: claimed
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
