---
id: bench-0006
layer: bench
title: "Interleaved A/B comparison with Mann-Whitney verdicts and an injected-regression test"
status: claimed
owner: claude-agent-bench2
branch:
claimed_at: 2026-12-10
depends: [bench-0005]
metric: bench.regression_detect_rate
---

## Goal

Implement ABAB (>= 5 each) comparison against main with Mann-Whitney U on per-run medians and better/worse/same/unknown verdicts; prove it with a build that adds a 0.3 ms busy pass.

## Context

Research 04 sections 4 and 8 (G1 perf gate: p < 0.01 and > 2% median).

## Acceptance criteria

- Injected 0.3 ms regression reported `worse` in 10 of 10 trials.
- Unchanged main reported `worse` in at most 1 of 20 trials.
- Verdict table fits in the 20-line terminal summary.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
