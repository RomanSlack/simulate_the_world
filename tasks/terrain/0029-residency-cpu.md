---
id: terrain-0029
layer: terrain
title: Terrain residency CPU under 1.5 ms p99 in the spin
status: open
owner:
branch: terrain/0029-residency-cpu
claimed_at: 2026-12-12
depends: [terrain-0028]
metric: valley-view/spin terrain_residency_ms p99 (spin.txt)
---

## Goal

After terrain-0028, terrain residency in the Valley View spin (spin.txt) is 5 to 6 ms at p99 on the L40S, which is most of the remaining hitch. The lead's gate for the whole sequence is residency p99 under 1.5 ms, with:
- missing-node counts unchanged;
- Dive stills identical to main.

Steps, each merged as it shows a measured gain:
- (a) A direct-indexed resident table and no CPU sort of the request list.
- (b) Page uploads batched into one staging write per frame.
- (c) Eviction.

Spin p99 per residency part before the sequence (L40S, two runs): page requests and uploads 1.6 to 1.9 ms; eviction 0.9 to 1.05; request sort and allocation loop 2.7; parallel job setup 1.0; drain, stamps and scans 0.2 to 0.4 each.

## Step (a), 2026-12-12

**Resident table.** `FxHashMap<CellKey, u32>` is replaced by a fixed open-addressing table: linear probing, backward-shift deletion, capacity twice the slot count, keys packed into a u64. It never rehashes. The hash map rehashed in place whenever its tombstones used up its free space, costing 3 to 5 ms on single frames (probe: 4 ms for 20 allocations).

**Requests.** The request list is bucketed by level in O(n). Only the part of each bucket that the generation cap lets through is selected (`select_nth_unstable`) and sorted, a chunk at a time. What is processed comes in the same order as before, with the same duplicate rule, so slots and tiles are assigned as before.

**Steal search.** The tile-steal search stops after a whole circle of misses until the next read-back (`tile_miss`).

**Results** (L40S, spin, unpaced, exclusive lock): 3 runs after; 4 runs before, from the two baselines (h3 and h6) taken on the same code.

| | After | Before |
|---|---|---|
| Part 4 (requests and allocation) p99 over the turns | 2.13 to 2.18 ms | 2.44 to 2.90 ms |
| Part 4 max over the whole run | 2.9 to 3.9 ms | 4.8 to 7.2 ms |
| Residency p99 (whole) | 5.10 to 5.18 ms | 4.87 to 5.91 ms (inside noise) |
| Missing-node mean | 1,498 to 1,516 | 1,341 to 1,628 |
| Near-missing p99 | 12 to 14 | 9 to 13 |

Residency p99 is dominated by the other parts.

**Checks:**
- Dive stills: 0 px over 4 codes against main. Max 1 to 2 codes, the same class as main against itself.
- stw-terrain tests pass on the pod, including a new resident-table test against a hash map.

## Step (b), 2026-12-12

**Change.** Pages delivered by the loader are staged during the page-request pass. `flush_uploads` then makes one `write_buffer_with` into an upload buffer, records one copy per page into its slot, and submits once before the frame. Before, there was one `write_buffer` per page, with a staging allocation each. A probe measured that at 0.9 ms for 256 pages, out of a 1.8 ms section; `loader.take` was a further 0.36 ms.

**Results** (3 runs each):
- Part 1 (page requests and uploads) p99: 1.68-1.72 ms before, 1.31-1.46 ms after.
- Residency p99: 5.10-5.18 ms before, 4.78-5.16 ms after.
- Missing mean: 1,261 to 1,509 after (unchanged). Near-missing p99: 11 to 14.
- Dive stills: 0 px over 4 codes against main.
- stw-terrain tests pass.

**Where the gate stands.** The frames at the residency p99 are the turn frames with a full generation cap (4,096 jobs) and a full upload cap (256 pages). Every part scales with that work: requests and allocation about 1.8 ms, uploads 1.4, job setup 0.9, eviction 0.5. Per-item tuning of each part will not reach 1.5 ms total.

What would reach it is taking the work off the render thread:
- Run residency for frame N on a worker thread while frame N renders, and use its jobs in frame N + 1 (one more frame of latency on data that is already 3 frames old by read-back).
- Or move allocation to the GPU (step (b) of the lead's original list).

## Parked, 2026-12-12 (owner priority: Valley View mountain shading)

Steps (a) and (b) are merged. The next step, agreed with the lead, is a worker thread with fixed latency; no code was written for it. The design notes are here for whoever picks it up.

**Fixed latency.** Frame N + 1 always joins the job started in frame N, never opportunistically, so what is drawn never depends on thread timing (terrain-0027).

**Split.** `GpuSelect` becomes two parts:
- A render part: `shared`, `ring`, `ring_next`, the window starts, `counters_in`, `deepest`, `capped`, the drained pending lists, and a cache of the 6 level-6 page slots.
- A Send core: the slot, tile, eviction and page-table tables, with `alloc`, `evict`, `take_tile` and `set_child`.

**Core.** A `Core` struct holds that core plus `pages`, `page_map`, `page_events`, `staged`, `loader`, `prefetch` and `jobs`, under the same field names, so the residency body of `prepare_gpu` moves over almost verbatim:
- It needs a gpu-free `page_slot` and `coarse_page`; the loop already uses an upload budget of 0.
- The sync_pages A/B branch stages `store.get(key).words()`.

**Per frame.**
1. drain (render).
2. On the first frame, `init_roots`, then build the Core.
3. Join last frame's worker.
4. Move the drained inputs and `near_gap` into the core.
5. Spawn this frame's worker with `Arc<Terrain>`. The engine already holds an `Arc`; add `prepare_gpu_pipelined` and keep `prepare_gpu` inline (latency 0) for tests and benches.
6. Write last frame's output: staged pages, edits (dedup moves into the worker), bounds, jobs, page-table mask.

**Measure.**
- The render-thread cost (join wait plus writes).
- Wall p99 paced at 60 Hz and unpaced.
- The missing-count change from the extra frame of age. The lead's condition: no measurable rise, or show the trade.
