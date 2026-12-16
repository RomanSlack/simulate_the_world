---
id: materials-0009
layer: materials
title: "Spike: history-free baked cache for the quartzite material on cliffs (map-view key pages with height)"
status: open
owner:
branch:
claimed_at:
depends: []
metric: geology.material GPU ms p99 at the west-face stand (target 0.20 on the 4070 SUPER, about 0.13 L40S) with pop_luma under 1e-4
---

## Goal

Find out whether a baked cache can take the quartzite material (`quartzite_eval`, geology's `geology.rock_material`) from 0.31 ms to the 0.20 ms line at the west-face stand (4070 SUPER). The cache must pass the ADR 0010 pop gate and keep ADR 0010 rule 7: what a frame shows must not depend on what was baked in earlier frames. A spike answers yes or no with numbers. It does not need to ship.

## Why a spike, and what has been ruled out

Measured on the L40S (p50, shared lock, field v19; `layers/materials/experiments.jsonl`, materials-0008 rows):

| | vv014 | West stand |
|---|---|---|
| `geology.rock_material` | 0.145 ms | 0.309 ms |
| All terms off (pass floor) | 0.044 | 0.042 |
| Varnish off | -0.034 | -0.088 |
| Lichen off | -0.016 | -0.061 |
| Grain off | 0 | -0.066 |
| Joints off | -0.017 | -0.051 |
| Cracks off | -0.023 | -0.039 |

- **Screen-space decoupling is ruled out** (materials-0008, 2026-12-12). It evaluated the octaves spanning 8 to 16 or 16 to 32 pixels at half resolution and carried them to each pixel by a gradient step. Both thresholds lost:
  - west stand: 0.326 and 0.332 ms against 0.309;
  - vv014: 0.182 and 0.166 ms against 0.145.
- The cost sits in octaves spanning 2 to 8 pixels. Reusing those below full resolution is visibly wrong, and the gather costs about what it saves.
- So the remaining lever is reuse **across frames** (a bake), or a cheaper noise per call (see Alternatives).

## Why the existing page cache does not fit as is

materials-0002's PVT (ADR 0018) has three problems here:
- It bakes 2D pages on one region's tangent plane, but the quartzite is a 3D solid function (beds, joints and streaks in planet-fixed 3D) shown on near-vertical cliffs.
- On a tangent plane, a cliff gets almost no texels.
- Its feedback-driven residency failed the pop gate: 7.0e-3 against 1e-4, because content depended on what had arrived.

## Design to test

- **Pages keyed in map view.** Use the cube-sphere key (face, i, j) at a level, as geology's cells are. Each texel stores the material's sun-independent terms evaluated at the texel's 3D surface point, (i, j, h_fine), with h from terrain's finest height. The terms are albedo ratio, relief gradient, sigma^2, stair share, slot depth and crack masks. The sun-dependent terms (`qz_crack_dark`, `qz_stair_comp`) stay per pixel from the stored inputs.
- **Cliffs.** A map-view texel on a 70 deg face covers about 3x its size along the slope. So choose the level from the slope-stretched footprint, store per texel the 3D point's height (or the slope frame), and sample anisotropically. Alternatively, test a second page set keyed on the joint-set A plane: the faces strike 108 deg, per geology's attitude.
- **History-free residency.** Two options:
  - (a) A fixed clipmap of levels around the camera, filled each frame in a budgeted, camera-only order. Before a page is ready, show the analytic material, so the output equals the analytic result within filter error whatever the history.
  - (b) A fade by bake age that is itself a pure function of camera time.
  Measure pop_luma for both.
- **Budget.** Bake cost per page at the Dive's camera speeds, inside ADR 0018's bake line.

## Acceptance (spike)

Report all of the following:
- `geology.rock_material` p50 and p99 at the west stand and vv014 (L40S; the lead times the 4070);
- bake ms per frame on the stand fly path;
- pop_luma (ADR 0010 Amendment 1);
- mean and band powers against the per-pixel material (`layers/geology/tools/vv014_spectrum.py`).

Then a go or no-go for materials-0008.

## Alternatives to measure first (cheap)

- **Hash cost.** `gnoise3` runs `pcg3d` at 8 corners per call. A per-cell hash shared by several octaves, or a cheaper integer hash, could cut the noise cost by a large part. This changes the pattern, which is allowed: discrete choices stay integer-hashed and deterministic. But it is a procgen-core contract change (an ADR), and every material using `gnoise3` would change.
- **Time one `gnoise3` call per pixel** in isolation on the L40S before choosing.

## Notes

- Lead 2026-12-12: if decoupled octaves left the west stand over the line, write the map-view bake up as a spike. This is that write-up (claude-agent-rock1).
- 2026-12-12 (lead order 1, measured first): the cheap alternative does not pay. A fast corner hash plus arithmetic gradients cut `geology.rock_material` by 4% at the west stand and 8% at vv014 (L40S), and the fast hash is statistically equivalent to pcg3d (index uniformity, value variance, spectrum, rendered mean and high-pass power). The cost is the per-octave trilinear value and derivative math and the octave count. No procgen-core ADR. Row in `layers/materials/experiments.jsonl`. The bake stays the only lever measured to be big enough.
