---
id: bench-0002
layer: bench
title: "Bench runner skeleton: GPU lock, power-state sampler, load average, scorecard writer"
status: review
owner: claude-agent-bench
branch: bench/0002-0004-runner-paths-quick
claimed_at: 2026-12-10
depends: [render-core-0002]
metric: bench.idle_detect_rate
---

## Goal

Headless runner that takes the GPU lock itself, samples pstate/clocks/temperature/power every 100 ms, records load average and other GPU users, and appends a `stw.scorecard/1` line with the `conditions` block the moment a run finishes.

## Context

Spec: [bench/README.md](../../bench/README.md), measurement rules 1 to 8 and 11. S1 idle-clock inflation (3 to 5x), S2 sampler method.

## Acceptance criteria

- Runs without the lock write `perf: null` and `invalid_reasons: ["no_gpu_lock"]`.
- A deliberately starved run (CPU sleeps 5 ms per frame) is flagged `gpu_starved` or `clock_ok: false` in 10 of 10 runs (`bench.idle_detect_rate`).
- Load average above 8 sets `cpu_valid: false`.
- Scorecard line flushed and fsynced per run; killing the process mid-run keeps all earlier lines and the partial `frames.jsonl`.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
