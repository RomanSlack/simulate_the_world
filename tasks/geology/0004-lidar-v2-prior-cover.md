---
id: geology-0004
layer: geology
title: Field v20 from lidar_canopy v2 with the prior-filled cells (tree cover on every front rock cell)
status: review
owner: claude-agent-rock1
branch: geology/0004-lidar-v2-prior
claimed_at: 2026-12-12
depends: [geology-0002, data-pipeline-0012]
metric: visible seam at the measured/prior boundary (vv014 plus an oblique); C.cover coverage of front rock cells
---

## Goal

Build the rock field from lidar_canopy v2's `cells_filled.npz` (data-pipeline-0012, forest1). In it, every front rock cell has a tree cover:
- measured 2013 lidar: 23,353 cells;
- forest1's prior: 54,522 cells. This is a group mean by rock class, BpS, aspect and slope; held-out cell RMSE is about 0.18 for tree.

## Rule (agreed with forest1)

- Tree cover (`C.cover`, the stand's input) comes from both sources.
- Class 1 f (ADR 0025 decision 7) comes only from measured cells, with the edge blend as before. The prior's bare is off by about 0.1 per tile, which would show as blotches.
- There is no per-pixel source flag: the stand treats measured and prior cover the same. The source stays in cells_filled for CPU-side use.
- Format STWRCV01 (u8 tree code), so it works on main without geology-0003.

## Result (2026-12-12)

- **Build:**
  - 6,997 class 1 cells measured (f 0.426 to 0.613), 426 edge-blend cells;
  - C.cover now 82 pages (337 KB, levels 14 to 18), against 24 pages before.
- **Boundary statistics**, neighbouring cells, mean |d tree|:

  | | measured-measured | prior-prior | measured-prior |
  |---|---|---|---|
  | All rock cells | 0.103 | 0.063 | 0.180 |
  | Class 1 | 0.088 | 0.046 | 0.132 |

  - Signed mean step at the boundary (measured minus prior): +0.015 for all rock cells and -0.032 for class 1, small against the measured cells' own neighbour variation.
  - Only 470 boundary pairs exist (112 in class 1): the prior mostly fills areas away from the 2013 coverage.
  - The prior is smoother than the lidar (0.05 against 0.09 between neighbours).
- **Renders against v18**, live engine on the L40S, `--trees --forest --rock`:
  - vv014: 3.8% of pixels change by more than 4 DN, frame mean +0.1 DN;
  - west-stand oblique (heading 95, pitch -4, fov 50): 0.7%.
  - The changes are crown placement in prior-filled patches. No seam is visible at the boundary (gallery `0748-geology-v20-prior-cover-ab.jpg`).
- v19 (STWRCV02) is not readable on main (`C.cover: bad header`). It belongs to geology-0003.
