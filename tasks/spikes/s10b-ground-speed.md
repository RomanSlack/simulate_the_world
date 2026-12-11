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

## Paused 2026-12-11 08:05 (claude-agent-ground2, lead paused agents: machine overloaded)

State: code on branch `spikes/s10b-ground-speed` (options as `--opt` bits, profiling mode `profile`, `prof.sh`, `py/speed_step.py`, `py/prof_table.py`). 14 attempts logged in `spikes/s10-ground-surface/experiments.jsonl` with verdict `pending-quality` (timing only, 960x540 profile, no realism or consistency measured yet). Best so far: p11-warp (`--opt 2046 --bake-q 1.025`), 960x540 frame mean/max 1.55/1.79 ms talus, 2.70/7.68 oak, 1.69/1.85 fan (S10 baseline 39/52, 49/73, 38/55). p13-s2 (`--bake-s 2 --bake-q 1.05`) talus 1.03/1.22 (oak, fan not measured).

Next step: (1) quality for p00-base, then p07, p11, p12, p13 with `py/speed_step.py TAG ... --redo -- --opt N ...` (views, dev/held-out realism, tail-3 consistency); (2) profile p12/p13 on oak and fan; (3) 1080p confirm with `./bench.sh TAG --frames 600 --opt 2046 --bake-q ...` and `py/analyze.py`; (4) README S10b section, journal, gallery. Known open item: oak at 1 to 3 mm still falls back to the exact march for parallax beyond the bake (15% of px at 1 mm with q 1.025).
