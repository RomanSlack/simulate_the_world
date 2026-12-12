---
id: terrain-0023
layer: terrain
title: Near-eye-first cluster generation with a per-frame budget
status: claimed
owner: claude-agent-terrain5
branch: terrain/0023-near-first-gen
claimed_at: 2026-12-11
depends: [terrain-0021]
metric: spin.txt replay (valley-view-0002), 5 warm runs, --no-near-shadows - frames over 1,000 missing near the eye after startup; terrain residency CPU p99
---

## Goal

At each spin start the generation loop makes up to 8,192 clusters in one frame (residency 8 to 15 ms), coarse first, and the ground at the eye still misses (0 to 3 frames over 1k per run, terrain-0021). Generate the clusters nearest the eye and inside the frustum first, spread the rest over frames within a budget of about 2 ms, and let the resident coarser parent stand in meanwhile (safe since terrain-0020).

## Acceptance

- spin.txt, 5 warm runs, `--no-near-shadows` (until lighting-gi's `plan_near` worker lands): no frame after startup with more than 1,000 missing near the eye.
- Terrain residency CPU p99 under 3 ms on the same runs.
- Determinism and crack bench gates as main; dive stills unchanged.

## Notes

- Lead, 2026-12-11: near-eye-first with a ~2 ms time budget.
