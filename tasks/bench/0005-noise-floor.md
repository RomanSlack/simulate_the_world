---
id: bench-0005
layer: bench
title: "Measure the perf noise floor and write noise.json"
status: claimed
owner: claude-agent-bench2
branch:
claimed_at: 2026-12-10
depends: [bench-0003]
metric: bench.perf_noise_p50_pct
---

## Goal

Run unchanged main 5 times on `stress-1000mph-100m` in full mode and record per-metric noise thresholds in `bench/noise.json`.

## Context

Research 04 section 6 (noise floor). S2 saw p5 to p50 within 2% inside one run and outliers to 1.5x from the desktop sharing the GPU.

## Acceptance criteria

- `bench.perf_noise_p50_pct` and `bench.perf_noise_p99_pct` measured and committed; targets 2% and 5%. If missed, the report says why (desktop in use, clocks unlocked) with the sampler data.
- Record whether the desktop was in use for every run.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
