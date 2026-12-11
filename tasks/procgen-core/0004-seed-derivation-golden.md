---
id: procgen-core-0004
layer: procgen-core
title: Seed derivation (pcg4d-style) with CPU/GPU golden vectors
status: claimed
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
