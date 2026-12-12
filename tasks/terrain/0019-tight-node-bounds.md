---
id: terrain-0019
layer: terrain
title: Tight node bounds, eviction guarantee and generation budget (owner's live LOD flicker and holes at the Valley View)
status: review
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

Scope extended by the lead (2026-12-11, valley-view-0002's live replay: drawn clusters collapsing to 17 in a 240 deg/s turn): eviction guarantee and a per-frame generation budget, shipped together.

## Result (claude-agent-terrain5, 2026-12-11)

See the layer README log entry for the three causes and their fixes. Counters, local RTX 4070 SUPER, shared lock, desktop in use:

| Scene | main | terrain-0019 |
|---|---|---|
| Standpoint (156,2, fov 40, eye 1.7): drawn / ancestors / missing / overflow / deepest | 97,014 / 4,159 / 67,246 / 2 / 28 | 73,742 / 0 / 0 / 0 / 26 |
| valley-walk: missing mean, ancestors mean, overflow frames | 74,212 / 6,563 / 99.9% | 633 / 190 / 0.4% |
| dive-orbit-to-summit: missing p99, ancestors p99 | 593 / 231 | 281 / 126 |
| dive-orbit-to-valley: missing p99, ancestors p99 | 453 / 170 | 224 / 106 |
| 240 deg/s turn (out/t19/turn.path.toml): max missing, missing 3 s after | 171,028 / 69,913 | 10,850 / 0 |

Determinism (`bench full`): dive-orbit-to-summit pose ok, leaves and drawn repeat; valley-walk pose ok, leaves repeat, drawn repeat false (same as main, 04b9a95). Gallery 964.

Not verified here: the live agent's `--input-script` replay (not on this branch). The headless turn replay shows no holes on either arm, so the live check is valley-view-0002's.
