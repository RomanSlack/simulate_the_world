---
id: procgen-core-0004
layer: procgen-core
title: Seed derivation (pcg4d-style) with CPU/GPU golden vectors
status: review
owner: claude-agent-procgen
branch: worktree-agent-a8efb23f423ff781e
claimed_at: 2026-12-10
depends: [procgen-core-0003]
metric: procgen-core/hash_cpu_gpu_mismatch
---

## Goal

Implement `seed4` and `rand01` with 32-bit integer operations only, including `layer_id`, `generator_version` and `world_seed`, and prove bit-identity between Rust and the GPU.

## Context

Spec: [layers/procgen-core/README.md](../../layers/procgen-core/README.md). (Seeds). Reference: Jarzynski and Olano 2020, JCGT 9(3).

## Acceptance criteria

- Golden-vector file (small, in git) of 10^4 inputs and outputs; the full test runs 10^7 keys (`procgen-golden` scene).
- `procgen-core/hash_cpu_gpu_mismatch` = 0 on the reference GPU and on llvmpipe.
- Seed stream passes PractRand to at least 2^32 bytes (or TestU01 SmallCrush) for keys walked in Morton order; report the result.
- Changing `generator_version` of one layer changes only that layer's seeds (test).

## Notes

Measure ns per `seed4` call on the GPU and record it for other layers' budgets.

## Outcome

- 2026-12-10 (claude-agent-procgen): `src/seed.rs` and `shaders/procgen.slang`. `seed4` = pcg4d absorb of `[key words..., stream]` into a per-layer state, plus one finalization pcg4d (two pcg4d per cell seed).
- `procgen-core/hash_cpu_gpu_mismatch` = **0** on the 10^7-key golden run (all levels, 31% edge/corner keys) plus 3 x 10^5 object and part keys, on the RTX 4070 SUPER (driver 580.178.04) and on llvmpipe (Mesa 25.2.8).
- PractRand 0.95 on Morton-ordered level-16 face-4 keys, 4 GB: **first design failed** (one pcg4d, no finalization: FAIL by 256 MB for seed[0] and by 1 GB for all 4 words, BCFN/FPF/TMFn). With the finalization round: **no anomalies in 217 results at 4 GB** for both streams (one "unusual" p = 9e-4 at 2 GB, gone at 4 GB).
- Goldens: deviation from the criterion, with reasoning. 10^4 explicit vectors as text are 885 KB, too big for a repo fixture. Committed `tests/fixtures/seed4_golden.txt`: digest over all 10^4 vectors (inputs and outputs) plus every 10th vector written out (1,000 lines, 89 KB), and `seed4_golden_digest.txt` over the 10^7-key run. Any changed seed fails a test either way. Re-record with `STW_BLESS=1` only together with a `generator_version` bump.
- Version isolation test: bumping layer 5's version changes all 20,000 of its tested seeds and none of 15 other layers'.
- GPU cost (through `tools/gpu-lock`, P0 2.5 to 2.8 GHz, desktop in use): one `seed4_cell` = **0.0075 ns aggregate** (1.3 x 10^11 calls/s; 4.2 M threads x 64 dependent calls in 2.02 ms p50).
