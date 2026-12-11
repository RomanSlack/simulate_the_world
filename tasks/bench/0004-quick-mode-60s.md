---
id: bench-0004
layer: bench
title: "bench quick under 60 s"
status: review
owner: claude-agent-bench
branch: bench/0002-0004-runner-paths-quick
claimed_at: 2026-12-10
depends: [bench-0002, bench-0003]
metric: bench.quick_wall_s
---

## Goal

Implement `bench quick --layer X` as specified: layer physics tests, 3-frame determinism hash, perf on the stress segment at 1080p (2 repeats), half-resolution images only for visuals.

## Context

AGENTS.md asks for about a minute; ARCHITECTURE.md section 9 says 3 min. The bench spec chose 60 s.

## Acceptance criteria

- `bench.quick_wall_s` <= 60 s for `--layer flight-camera` and `--layer render-core`, excluding build and lock wait.
- Output at most 20 lines; quick p99 labelled `indicative`.
- No perf numbers are ever produced from half-resolution renders.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
