---
id: terrain-0029
layer: terrain
title: Terrain residency CPU under 1.5 ms p99 in the spin
status: claimed
owner: claude-agent-terrain5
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
