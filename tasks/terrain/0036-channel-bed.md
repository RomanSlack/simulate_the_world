---
id: terrain-0036
layer: terrain
title: Bed below the water in wetted channels (ADR 0033 point 1), contract test first
status: claimed
owner: claude-agent-rivers
branch: terrain/0036-channel-bed
claimed_at: 2026-12-12
depends: [water-rivers-0004]
metric: rivers/terrain_above_water_share
---

## Goal

ADR 0033 point 1: inside the wetted width of a river, terrain applies only the non-positive part of its procedural refinement, so no refinement pokes through the water surface. Data levels stay untouched. Drafted by water-rivers for the terrain owner's review (no active terrain agent on this, lead 2026-12-12). Everything stays behind the app's `--rivers` until accepted.

Step 1 (this task's first commit): the contract test `terrain-channel-bed`. It measures, at channel points of the baked river product, how far terrain stands above the water surface at each vertex level. Data levels and refinement levels are reported separately, so we know what the patch can and cannot fix before writing it.

## Acceptance criteria

- `terrain-channel-bed` reports the share of wetted points with terrain above the water surface by more than 0.05 m, split by level (data, data + refinement).
- If refinement levels show a violation: CPU `eval` and GPU `cs_generate` clamp the refinement to <= 0 where `distance_to_water_m` < 0, the test shows 0 violations from refinement, terrain lidar metrics unchanged, generation within budget.
