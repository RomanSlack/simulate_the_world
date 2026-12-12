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

## Cost model (2026-12-12, before building; lead's request)

Inputs measured on the L40S (p50, shared lock, field v20 or v19):

| Quantity | vv014 | West stand |
|---|---|---|
| Quartzite pixels (fixed exposure, terms on vs off) | 472k (19%) | 683k (33%) |
| `geology.rock_material` | 0.133 ms | 0.283 ms |
| Pass floor (all terms off: depth, normal, stores) | 0.045 ms | 0.044 ms |
| Term cost per pixel ((material - floor) / pixels) | 0.19 ns | 0.35 ns |

The west stand is costlier per pixel because near pixels keep more octaves above their 2-footprint cut.

**Working set (texels).** One texel per pixel at the matching level, times:
- 1.33 for the mip chain (trilinear between two levels);
- s for the cliff stretch: map-view texels on a face of slope theta cover 1/cos(theta) along the fall line, so 1 on benches and 2 to 3.5 on 60 to 73 deg faces; take s = 2.5 for the faces;
- p = 1.5 to 2 for page granularity and borders.

That gives W of about 5 to 7 x pixels: vv014 about 2.4 to 3.3 M texels, west stand about 3.4 to 4.8 M. Memory at 16 B per texel (ratio rgb, relief gradient 2, sigma^2, stair share, slot depth, two crack masks at 8 to 16 bit) is 40 to 80 MB.

**Bake cost.** A texel costs about what a pixel's sun-independent terms cost (same function, no depth or normal work, coherent): 0.19 to 0.35 ns. A full fill is 0.5 to 1.7 ms at these stands, a one-time cost amortised over frames.

**Per-frame cost at a static view** = pass floor + sampling + per-pixel sun terms:
- floor 0.044 ms;
- sampling: anisotropic, two levels, 4 to 8 taps of one or two textures. Measured analogue: the decoupled-octave gather (6 texel loads plus 4 depth reads per sample, up to 4 samples) added 0.01 to 0.02 ms at 683k pixels, so take 0.02 to 0.04 ms;
- sun terms (`qz_crack_dark`, `qz_stair_comp` from stored inputs): bounded above by the cracks term's whole cost (0.039 ms west), take 0.02 to 0.04 ms.

Total 0.08 to 0.12 ms L40S at the west stand, so **0.12 to 0.18 ms on the 4070** (x1.5): under the 0.20 line. vv014 comes out about 0.07 to 0.09 L40S, about 0.11 to 0.14 on the 4070, against its 0.10 line: at or slightly over.

**Moving camera.** Rebake per frame = W x (level churn + newly visible share):
- a Dive descent from 3 km to 300 m over 600 frames shifts the footprint by 3.3 levels, 0.55% of W per frame;
- lateral motion and smooth turns reveal about 1% per frame;
- so 1.5% of 4 M texels = 60k texels, about 0.02 ms per frame.

West stand moving: 0.10 to 0.14 ms L40S, 0.15 to 0.21 on the 4070, so **at the line**.

A fast turn (90 deg in under 1 s) reveals the whole set. With a capped bake budget, the uncached pixels fall back to the analytic material, so those frames cost the analytic 0.28 ms (0.42 on the 4070) for that share. The p99 on turn-heavy paths therefore stays near today's.

**Verdict of the model.** A bake can reach the 0.20 line at a static or slowly moving west stand, but only just. It cannot fix worst-case frames without a fallback cheaper than the analytic material. That needs a coarser resident level as fallback, which brings back history dependence; its pops must then be measured against the 1e-4 gate. The largest uncertainties are the cliff stretch s and the sampling cost, which change W and the floor by up to 2x.

Measure these two first (half a day):
- s from the rock pixels' slopes at both stands;
- a sampling microbenchmark: one anisotropic two-level fetch per rock pixel from a dummy atlas, in the material pass.
Build the bake only if floor + sampling + sun terms stays under 0.09 ms L40S at the west stand.

## Notes

- Lead 2026-12-12: if decoupled octaves left the west stand over the line, write the map-view bake up as a spike. This is that write-up (claude-agent-rock1).
- 2026-12-12 (lead order 1, measured first): the cheap alternative does not pay. A fast corner hash plus arithmetic gradients cut `geology.rock_material` by 4% at the west stand and 8% at vv014 (L40S), and the fast hash is statistically equivalent to pcg3d (index uniformity, value variance, spectrum, rendered mean and high-pass power). The cost is the per-octave trilinear value and derivative math and the octave count. No procgen-core ADR. Row in `layers/materials/experiments.jsonl`. The bake stays the only lever measured to be big enough.
