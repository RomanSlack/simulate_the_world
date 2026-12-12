---
id: terrain-0019
layer: terrain
title: Tight node height bounds below data resolution (owner's live LOD flicker at the Valley View)
status: claimed
owner: claude-agent-terrain5
branch: terrain/0019-tight-node-bounds
claimed_at: 2026-12-11
depends: [terrain-0003, terrain-0006]
metric: selection counters at the Valley View standpoint (missing, ancestors, overflow, deepest level); dive determinism and cracks unchanged
---

## Goal

Node height bounds below data resolution added the whole refinement amplitude sum (`refinement_pad`,
about 4.7 m on 1 arc-second data). Near a camera 1.7 m above such ground, centimetre nodes below the
frame stayed inside the frustum and split to level 28. At the Valley View on main that meant 67,246
missing nodes, 4,159 clusters drawn by an ancestor, and the request list full every frame: LOD going
in and out while walking (owner report, 2026-12-11).

## Change

Nodes at least 4x finer than their data cells bound the refinement term `f(x) sum_w amp_w n_w(x)`
itself: octaves of wavelength >= 4 nodes are evaluated at the node centre plus a gradient bound
(max |grad n| 2.92 per lattice cell measured, 3.5 used) over the half diagonal; finer octaves count
their full amplitude; the slope factor f takes the quadrant slopes of the 3 x 3 data points widened
by their spread. GPU `refine_interval` in `shaders/select.slang`, CPU twin
`select::refinement_interval`. Test: `node_bounds_contain_refined_surface`.

## Acceptance

- Standpoint counters before/after (owner view, eye 1.7 m, fov 40).
- Dive paths: no new missing/fallback, determinism (bench) and crack bench unchanged.
- Terrain tests pass, clippy clean.
