# ADR 0005: The bench is the referee; perf and physics are hard gates

**Status:** Proposed
**Date:** 2026-12-10
**Affects:** all layers, `bench/`, merge process

## Context

Hundreds of agents will change the engine concurrently. Without an automated, trustworthy, hard-to-game referee, quality drifts and performance erodes. Research: [../research/04-hill-climbing-and-evaluation.md](../research/04-hill-climbing-and-evaluation.md).

## Decision

- A headless bench renders golden camera paths and per-layer scenes and writes one scorecard JSON line per run to `out/scorecards.jsonl` the moment it finishes.
- Gate order (first failure stops the merge): hygiene (build, tests, determinism hash) -> **perf** -> **physics** -> realism -> judge panel -> human spot check.
- **Frame time definition:** for each frame, the larger of CPU frame time (start of frame to submit) and GPU frame time (first to last timestamp of the frame), measured in a pipelined loop with the GPU kept busy. Both are also reported separately.
- **Perf gate:** p99 frame time at or under **10.0 ms at 1920x1080** on every golden path on the reference machine ([../HARDWARE.md](../HARDWARE.md)), each pass within its line in `bench/budgets.toml`, VRAM within 10 GB.
- **Realism rule:** the task's target metric must improve beyond its measured noise, and no other metric may regress beyond noise (Pareto). Held-out results must move the same way as public ones.
- Bench code, references, and budgets are protected (CODEOWNERS). Held-out data never enters the repo; agents see held-out results only as pass or fail.
- Merges go through a merge queue that re-runs the gate on top of current `main`.

## Alternatives considered

| Option | Why not |
|---|---|
| p95 frame-time gate | Hitches during streaming are exactly what "100 FPS everywhere" rules out |
| Single weighted quality score | Invites trading one layer's quality for another's; the Pareto rule prevents it |
| Human review of every change | Does not scale to swarms; humans spot-check instead |

## Consequences

- Every layer needs bench scenes and metrics to reach M3.
- A blind human study must validate perceptual metrics before agents climb them.
- The reference machine (or a dedicated runner with the same GPU) must run the gate exclusively.

## How we would know we were wrong

Merged changes that pass the gate look worse to humans (metrics are being gamed or do not track perception), or the gate is so noisy that good changes are routinely rejected.
