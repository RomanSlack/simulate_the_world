---
id: bench-0007
layer: bench
title: "Determinism hash over node payloads, poses, and per-GPU image hashes"
status: claimed
owner: claude-agent-bench2
branch:
claimed_at: 2026-12-10
depends: [bench-0003]
metric: bench.determinism_pass
---

## Goal

Compute the determinism hash: integer or quantized node payloads plus camera poses (cross-machine), and image hashes pinned per (GPU model, driver).

## Context

S2: GPU FMA makes float results differ from CPU by up to 0.37 mm, so cross-machine hashes must use integer or quantized data. Research 04 pins golden images per GPU and driver. See bench open question 4.

## Acceptance criteria

- Same path rendered twice on the reference machine: identical node, pose and image hashes.
- Node and pose hashes identical between the reference GPU and llvmpipe on 3 frames of `dive-orbit-to-valley`.
- A one-ulp change in a generator constant changes the node hash (test).
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
