---
id: terrain-0036
layer: terrain
title: Bed below the water in wetted channels (ADR 0033 point 1), contract test first
status: review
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

## Result of step 1 (2026-12-12, claude-agent-rivers): the refinement clamp is not needed

`cargo test --release -p stw-terrain --test channel_bed -- --ignored --nocapture`, CPU, Big and Little Cottonwood box (40.56 to 40.66 N, 111.80 to 111.60 W), 5,139 points. Points are at segment midpoints, on the centreline and at +-0.5 of the half width. 97% of them sit on level-23 lidar pages.

The table gives terrain minus water surface:

| Vertex level | above by > 0.05 m | above by > 0.3 m | median | p95 |
|---|---|---|---|---|
| data | 29.5% | 12.8% | -0.06 m | 1.11 m |
| data + 1 | 29.5% | 12.8% | -0.06 m | 1.11 m |
| data + 3 | 29.6% | 12.8% | -0.06 m | 1.09 m |
| data + 6 | 29.5% | 12.8% | -0.06 m | 1.09 m |
| level 20 | 75% | 40% | +0.22 m | 1.38 m |
| level 18 | 95% | 92% | +2.1 m | 7.1 m |
| level 16 | 97% | 96% | +9.3 m | 27.6 m |

- **Refinement adds nothing measurable.** Its amplitude at these pages is millimetres. Clamping it to <= 0 in the channel (ADR 0033 point 1 as written) would change none of these numbers, so I did not write the CPU and GPU patch.
- **Terrain at data level stands above the water.** It is above the surface on 24% of centreline points; on lidar-snapped centrelines it is 21% above 0.05 m, 7% above 0.3 m, p95 0.41 m. This comes from the data itself (lidar returns from the water and boulders, against a monotone lower-envelope surface), not from refinement.
- **Coarse levels fill the trough.** This is why far creeks look dashed: by level 18 the terrain is 2 m above the water at the median.

Recommendation: amend ADR 0033 point 1. Terrain changes nothing. `water-rivers` draws its surface over terrain within a level-dependent tolerance: its height test against the water surface grows with the terrain level's trough error. Grass and plants stay out of the channel by placement (grass-0003). Carving data levels stays rejected unless the 7% at > 0.3 m shows up as rock through the water at B4.

The test stays as the contract check. It is `#[ignore]` because it needs data.
