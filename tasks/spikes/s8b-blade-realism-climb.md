---
id: spikes-s8b
layer: spikes
title: "S8b: hill-climb the grass blade toward reality (measured anatomy, micrograph statistics, cost)"
status: review
owner: claude-agent-s8b
branch: worktree-agent-afbc5144fd7b0b66d
claimed_at: 2026-12-10
depends: [spikes-s8]
metric: micro/blade_realism_score (composite, defined in this task) at relief cost <= 3 ms p99
---

## Goal

S8 proved the zoom works but looks plastic next to real micrographs, shimmers below 10 mm, and costs about 6 ms in relief. Climb it toward reality with a real metric, in small measured steps.

## Acceptance

- Define `micro/blade_realism_score` before climbing: (a) anatomy statistics vs literature with sources (cell length/width distributions, wall waviness for grass long cells, stomata density and spacing, silica and cork short cells, prickle hairs, venation spacing), (b) image statistics vs evaluation-only reference micrographs in `bench/references/heldout/micro/` (gitignored, licence recorded in a manifest; never read by the engine): radially averaged power spectrum, luminance histogram, and a perceptual metric such as LPIPS or SSIM at matched scale, (c) temporal shimmer (pixel luminance variance under slow camera motion), (d) GPU cost under exclusive gpu-lock with clock verification.
- Climb: one change at a time, every attempt (kept or reverted) logged to `spikes/s8b-blade-realism/experiments.jsonl` with score before and after.
- Targets: relief at most 3 ms p99, shimmer below the S8 baseline by at least 5x, and a measurable gain on the realism score; contact sheets before vs after in the gallery.

## Result (claude-agent-s8b)

Score 0.583 -> 0.598 (realism gain, mostly SEM look); shimmer 9.0 -> 6.9 prefilter only, 4.5 with `--taa` (target 5x not met); main pass p99 7.66 -> 5.75 ms default, 4.77 ms with `--opt 15` (3 ms not met). Before/after sheets and the climb chart in `gallery/2026-12-10/230-s8b-*`. See [the spike README](../../spikes/s8b-blade-realism/README.md).
