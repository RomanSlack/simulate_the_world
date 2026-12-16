# ADR 0008: Persistent and replayable simulation state is integer or fixed-point; GPU floats are for ephemeral output only

**Status:** Proposed
**Date:** 2026-12-10
**Affects:** `world-state`, every simulation layer (growth, erosion, water, animals), `procgen-core`, `core-coords`, `bench`

## Context

ADR 0007 (with amendment A3 from the world-state spec) requires whole-state bit-exact replay for iterated simulations: a tiny difference in year 3 of a tree's growth compounds into a different tree by year 80.

Measured 2026-12-10 (core-coords-0006, journal "geo chain part 2"): a SimTime replay hash matched across CPU runs, processes, and llvmpipe, but **not** on the RTX 4070 SUPER. Integer values agreed; f32 values did not. Slang's `precise` qualifier does not survive the naga path, so the driver fuses multiply-adds (FMA) and flushes denormals to zero. Spike S2 had already measured CPU/GPU float differences up to 0.37 mm. Spike S5 showed CPU growth replay is bit-exact across thread counts, because it used integer hashing for decisions and deterministic CPU float order.

## Decision

1. **State that persists or is replayed** (anything stored in, or rebuilt from, the world-state event log, and anything carried from one simulation step to the next) is stored and advanced in **integers or fixed-point** whenever it runs on the GPU, or is computed on the **CPU** in a fixed evaluation order with no fused or reassociated float math (`-C target-feature` pinned, no fast-math, no platform `libm` variance: use a pinned software implementation such as `libm` crate for transcendental functions).
2. **GPU floats are allowed for ephemeral output**: anything recomputed every frame from persistent state (geometry, shading, positions within the S2 tolerance). These follow AGENTS.md rule 3's continuous-value tolerance.
3. **Every replayable simulation has a replay-hash test** in the bench on at least two backends (CPU plus GPU, or CPU plus llvmpipe) before it may write events.
4. Revisit if naga gains a working `precise`/no-contraction path for SPIR-V, which would allow GPU float simulation with explicit no-FMA guarantees.

## Alternatives considered

| Option | Why not |
|---|---|
| GPU float simulation with tolerances | Iterated simulations diverge; tolerance on a tree's final shape is not definable |
| Store simulation outputs instead of replaying | Rejected in ADR 0007 (size: S5 grown tree 1.4 MB vs 78 B event) |
| Force `precise` by hand-written SPIR-V | Fragile, per-driver, bypasses the accepted stack (ADR 0001) |

## Consequences

- GPU-accelerated growth or erosion needs fixed-point formulations (for example 32.32 or 16.16 positions in tree-local frames). Measure the cost before committing a simulation to the GPU.
- CPU simulations must avoid `f32::mul_add` auto-generation and platform math; clippy lint or a test guards this.
- The bench gains a cross-backend replay test.

## How we would know we were wrong

Fixed-point GPU simulation is too slow or too imprecise for a needed simulation, and CPU throughput cannot meet promotion demand at flight speed.
