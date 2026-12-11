---
id: spikes-s7
layer: spikes
title: "S7: measure appearance consistency across LOD (the consistency contract)"
status: review
owner: claude-agent-s7
branch: worktree-agent-a0051f9e5eb428c47
claimed_at: 2026-12-10
depends: [spikes-s1b]
metric: per-level error in mean height, albedo, and normal distribution between a node and its children
---

## Question

ADR 0002's consistency contract (children aggregate to their parent) is the core idea preventing visible jumps when zooming, and it has never been measured. On the S1/S1b terrain: how large are the mismatches between levels in mean height, mean normal, slope distribution, and shaded brightness, and do they produce visible popping?

## Acceptance

- Metric implementation: render or evaluate node N and its children (downsampled) and compare height mean, normal distribution (e.g. mean normal and roughness), and shaded luminance under a fixed sun. Report per level.
- Reproduce the known bug: ridged octaves are not zero-mean (+289 m at level 1 per the procgen-core spec); show the fix (zero-mean transform) brings the metric down.
- A visual of a zoom where popping is visible before the fix and not after (frames or video), and a chart of the metric per level.
- A recommendation for the bench metric definition and threshold.
