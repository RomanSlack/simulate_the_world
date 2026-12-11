---
id: spikes-s10b
layer: spikes
title: S10b ground surface speed (250-300 ms to under 1.5 ms)
status: claimed
owner: claude-agent-ground2
branch: spikes/s10b-ground-speed
claimed_at: 2026-12-11
depends: [spikes-s10]
metric: ground/gpu_ms_p99
---

## Goal

S10 (spikes/s10-*) kept a sieve-curve ground representation that scores 0.969 realism on held-out photos, but costs 243 to 299 ms p99 per 1080p frame. Bring it under the ground share of the materials budget (target 1.5 ms p99 at 1080p, full clocks) without losing more than 0.01 realism or breaking the cross-scale agreement (mean 1.1 to 1.4 levels of 255).

## Acceptance

- p99 GPU ms per site (fan, talus, oak) at 1080p, exclusive lock, clocks verified; report each optimisation as its own experiment line.
- `ground/realism_score` held-out within 0.01 of 0.969.
- Cross-scale agreement no worse than S10.

## Notes

S10's own suggestions: cheaper normals and shadows, half-resolution marching with upsample, a height pyramid (min/max mip) for empty-space skipping. Profile first (per-pass timestamps in profiling mode) and attack the biggest pass. Keep each exclusive lock hold under about 10 minutes.
