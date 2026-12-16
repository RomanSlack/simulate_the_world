---
id: spikes-s10b
layer: spikes
title: S10b ground surface speed (250-300 ms to under 1.5 ms)
status: done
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

## Resumed and finished 2026-12-11 (claude-agent-ground2, all runs on the L40S pod via tools/remote)

Result in the [S10 README, section S10b](../../spikes/s10-ground-surface/README.md):
- **Speed:** 1080p descent p99 on the L40S.
  - S10: 118.9 / 140.3 / 115.7 ms (talus / oak / fan).
  - Candidate A: 6.74 / 4.02 / 3.12 ms.
  - Candidate B (half-res bake): 3.03 / 2.28 / 2.11 ms.
- **Realism:** held-out 0.9702 (A) and 0.9703 (B), against 0.9686 for S10: within 0.01.
- **Agreement**, self-reference (mean |bias| / worst / mean block p95):
  - A: 1.76 / 4.74 / 7.75.
  - B: 1.92 / 6.73 / 8.74.
  - S10: 1.40 / 5.16 / 8.05.
  - A matches or beats S10 on worst and p95 and is 0.35 levels worse on the mean; B is worse on all three.
- **Not met:** 1.5 ms p99. Reference-machine (RTX 4070 SUPER) timing of A and B is not done yet; the lead scheduled it for later.
- **Fixed since the pause:** oak at 1 to 3 mm. A 512 px margin with q 1.05 removes the fallback (oak max 4.07 ms).
- **Lead decides:** A or B, and whether the 0.35-level mean-bias loss is acceptable.

## Lead decisions (2026-12-11)

- Config A is the default (agreement no worse on worst bias and p95; the 0.35-level mean-bias loss is accepted). B stays a measured option; adopt it only once its agreement matches A.
- Reference-machine (RTX 4070 SUPER) timing of A and B: scheduled by the lead for a night run when the owner is not using the PC.
- Next levers (new task when picked up): talus fall-back spikes, per-texel sun visibility, octave composite lookup, re-fit calibration tables.
