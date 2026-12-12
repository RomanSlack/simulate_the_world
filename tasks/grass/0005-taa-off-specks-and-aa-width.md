---
id: grass-0005
layer: grass
title: "Near-black specks on blades with TAA off; STW_GRASS_AA=1 draws wider, different blades"
status: claimed
owner: claude-agent-rock1
branch: grass/0005-taa-off-specks
claimed_at: 2026-12-12
depends: []
metric: near-black pixel count on the summer near grass still with --taa off (bench/snow/grass_dots.sh), and blade width vs the species table with STW_GRASS_AA=1
---

## Goal

Two grass items from the snow-ice-0004 dots test (gallery 2026-12-12 1477; bench/snow/grass_dots.sh; summer near grass at the owner pose, heading 200, pitch -12, 2012-06-25T19:30, `--warm 400`).

(a) **Isolated near-black pixels with TAA off.** There are 179 with `STW_GRASS_AA=0` and 53 with `=1`. With TAA on there are 0, but TAA may only be hiding them. Find out whether they are a coverage edge case (the analytic `dpx` from `fwidth(z)` on sub-pixel strips, or the 1/255 alpha discard) or a NaN or negative value from `leaf_shade2` (for example `normalize` of a zero tangent at the AA margin). Fix the cause, not the symptom.

(b) **`STW_GRASS_AA=1` (v12 prefilter) draws visibly wider, different-looking blades** than v11 at the same pose. The view is dominated by broad strips, not the fine cured leaves. Check whether the WMIN floor (`WMIN_TIP_PX`) and the half-pixel margin are applied twice, or whether the width ratio `aa` is lost. Then decide whether v12 can become the default.

## Acceptance

- (a) Near-black pixels with TAA off are 0, or explained as legitimate (deep self-shadow), by a per-pixel dump of the offending fragments.
- (b) Mean projected blade width in px with AA=1, at 5, 10 and 20 m, against the species widths times the footprint. Within 20%, or the difference is explained.
- The summer owner view is unchanged within noise with the default settings (bench/snow/merge_check.sh method).
