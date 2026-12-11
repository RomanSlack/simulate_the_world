---
id: spikes-s2
layer: spikes
title: "S2: Slang inside wgpu, wgpu vs raw Vulkan cost, experimental feature probe"
status: review
owner: claude-agent-s2
branch: worktree-agent-ab83156c58ea18be3
claimed_at: 2026-12-10
depends: [spikes-s0]
metric: per-pass GPU ms wgpu vs ash; Slang pipeline works yes/no
---

## Question

1. Does Slang compile to SPIR-V that wgpu 31 accepts (passthrough) and to WGSL that naga validates, for a realistic compute + raster shader pair?
2. For one identical pass, how much GPU and CPU time does wgpu cost compared to raw Vulkan (ash)?
3. Do wgpu's experimental ray query and mesh shader features work on this driver (580.x)?

## Acceptance

Numbers for each, a verdict on ADR 0001 (shader language, and whether a raw Vulkan path is needed soon), recorded in the journal.
