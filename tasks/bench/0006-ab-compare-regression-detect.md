---
id: bench-0006
layer: bench
title: "Interleaved A/B comparison with Mann-Whitney verdicts and an injected-regression test"
status: review
owner: claude-agent-bench2
branch: worktree-agent-a0c78b65676cda5cc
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

## Result (claude-agent-bench2, 2026-12-11)

- `bench compare A B` (bench/README.md "A/B compare"): 20 interleaved pairs (AB, BA, ...) of 200-frame blocks in two `bench serve` processes, fresh scenes, effect with 95% bootstrap CI, exact signed-rank (decides) and Mann-Whitney U (reported), MDE, verdict table of 9 to 12 lines.
- Unchanged (A/A): **0 of 20 `worse`** at the default 2% threshold (block A re-analysed offline, block B live); with a 1% threshold 1 of 20, plus a false `better` in 25 A/A runs overall, which is why the default is 2%.
- Injected 0.3 ms: 7 of 10 `worse` (+18.1 to +20.6%; expected about +19%), 3 refused as invalid (4, 6 and 7 valid pairs: the GPU sat at its 220 W power cap and 23 to 25 of 40 blocks fell below 2,500 MHz), none `same` or `better`; target 10/10 missed because of the validity gate, not a missed detection.
- Deviation from the spec text: the verdict uses the paired signed-rank test on pairs instead of MWU on per-run medians (MWU p still reported); reasons in the README.
- Every run under one exclusive `tools/gpu-lock` call per block, GPU busy >= 0.8 and every 100 ms clock sample recorded per block.
