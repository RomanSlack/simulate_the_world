---
id: grass-0005
layer: grass
title: "Near-black specks on blades with TAA off; STW_GRASS_AA=1 draws wider, different blades"
status: review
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

## Result (2026-12-12, rock1)

Measured on the L40S at the dots pose (bench/snow/grass_dots.sh view), `--taa off`, `--warm 400`. Specks are counted as pixels with max(r, g, b) < 8 whose 5 x 5 median is over 60: 2,793 with AA=0 and 758 with AA=1. The 179 and 53 in the task used an unrecorded threshold; this one is stricter about context.

**(a) Not a coverage edge case and not a NaN. It is lighting-gi's one-ray contact shadow, which is designed to be accumulated by TAA.**
- **Dump** (STW_DUMP_LIGHT=1, AA=0, deterministic run to run, max |diff| 1 DN):
  - color.hdr at the specks is finite and positive: mean 0.003 / 0.005 / 0.002, minimum 0.0007, no NaN, no negatives. The neighbours are about 30x brighter.
  - 91% of the specks sit on pixels where light.sun_vis is under 0.1, against 10% of their neighbours.
  - sun_vis in the grass is binary salt-and-pepper: 8% of pixels at 0, none in (0.1, 0.9), in blade-shaped dashes.
  - lighting-gi's SunParams documents this: "Live contact uses one ray per pixel jittered over the disc (blue noise), so single Live frames are noisy at blade scale; temporal accumulation is the consumer's".
- **Arms** (AA=0, specks under 8 DN):
  - shipped: 2,793;
  - --no-near-shadows (the near-terrain march): 2,793;
  - --no-sky-vis: 2,703;
  - --no-sun-vis: 582.
- **The remaining 582 px** (0.03% of the frame) are on round elements (culms and involute leaves) 79% of the time and on back-lit flat leaves 19% of the time, by a blade-branch debug colouring (diagnostic only, not committed). They are finite and dark: the low end of the cylinder and transmission shading at sub-pixel size without coverage AA. Not fixed.
- **No grass change.** The fix belongs to the configuration. TAA is on by default for --stand stills and the live app, so 0 specks there. A TAA-off still that should be clean needs LightingMode::HistoryFree (16 contact rays). Switching the engine to that whenever TAA is off would change every non-stand headless run, including the Dive timing runs, so I did not.

**(b) STW_GRASS_AA=1 draws wider blades by design: the v12 count prefilter keeps every element at least WMIN_PX = 1.5 px and widens the survivors to keep leaf area (Cook et al. 2007).** WMIN and the margin are not applied twice: the geometric tip floor WMIN_TIP_PX is undone by `aa` in the alpha, and the half-pixel margins only carry the edge falloff. Projected leaf base widths, computed from the shader's count and cap logic (fov 40 at 1080p, 1,484 px/rad; not measured from pixels):

| | species px | v11 (AA=0) | v12 (AA=1) | v12 / species |
|---|---|---|---|---|
| PSSP6 5 / 10 / 20 m | 0.89 / 0.45 / 0.22 | 0.89 / 0.87 / 1.80 | 1.50 / 1.50 / 1.62 | 1.7 / 3.4 / 7.3 |
| POSE | 0.36 / 0.18 / 0.09 | 0.36 / 0.18 / 0.22 | 1.50 / 1.50 / 1.50 | 4.2 / 8.4 / 17 |
| ACHY, HECO26 | 0.45 / 0.22 / 0.11 | 0.45 / 0.28 / 0.56 | 1.50 / 1.50 / 1.50 | 3.4 / 6.7 / 13 |
| LECI4 | 2.67 / 1.34 / 0.67 | 2.67 / 2.01 / 4.04 | 2.67 / 1.66 / 3.32 | 1.0 / 1.2 / 5.0 |
| DISP | 0.74 / 0.37 / 0.19 | 0.74 / 0.43 / 0.86 | 1.50 / 1.50 / 1.50 | 2.0 / 4.0 / 8.1 |

- The 20% acceptance cannot hold for any species narrower than 1.5 px: v12 replaces fine sub-pixel leaves with fewer 1.5 px strips (PSSP6 keeps 65 of 110 leaves at 5 m, POSE 7 of 30). That is the "broad strips" look.
- v11 is not true to width either: from 20 m the cap thins it too (PSSP6 1.8 px at 20 m).
- Decision: v12 should not become the default as is. The next experiment is WMIN_PX 1.5 to 0.75 (equal to the tip floor). Analytic coverage (`aa` = width / geometric width) already keeps sub-pixel blades continuous, so more and thinner elements should hold the v12 flicker gain with a finer look. Measure with layers/grass/tools/flicker.sh and grass.place/draw cost before deciding.

No code changes, so no owner-view before/after was needed (the summer default is untouched).

## Follow-up: WMIN_PX 0.75 trial (2026-12-12, rock1; lead request)

Trial knob: `STW_GRASS_WMIN_PX` (overrides the v12 count floor; branch grass/0006-wmin-trial). L40S runs: layers/grass/tools/flicker.sh (valley-walk, 1080p) and the owner view with --per-pass (--warm 400, TAA on, exclusive lock, 2 interleaved runs; SM clock at or above 90% of peak in 67 to 82% of samples).

| | v11 (default) | v12 WMIN 1.5 | v12 WMIN 0.75 |
|---|---|---|---|
| d2 walk, TAA on | 7.81 | 7.96 | **6.12** |
| d2 standing (wind), TAA on | 1.73 | 1.39 | 1.41 |
| d2 walk, TAA off | 25.9 | 17.3 | 15.3 |
| grass.draw p50 ms (owner) | 0.554 | 0.490 | 0.509 |
| grass.place / canopy p50 ms | 0.196 / 0.470 | 0.194 / 0.468 | 0.196 / 0.470 |
| owner ground band mean Y vs v11 | 1 | 1.093 | 1.127 |

Leaf base widths with WMIN 0.75 (computed from the shader logic): species widths are kept down to 0.75 px, so the factor against the species drops to x1.0 to 2.1 at 5 m (PSSP6 0.89 px, true to width; POSE 0.75 px against 0.36) and x1.7 to 4.2 at 10 m. From 20 m the bucket cap (16) still sets the width (PSSP6 1.62 px, x7.3).

Verdict:
- WMIN 0.75 gives the lowest walking flicker with TAA on, 22% under v11. Standing flicker matches v12, and it is 8% cheaper than v11 to draw.
- Not proposed as the default yet. Both v12 arms change the near field's look (gallery 2026-12-12/2200): tufts over bare ground become an even lawn of leaning strands, 97.9% of owner-view pixels move by more than 4 DN, and the ground band is 12.7% brighter. That needs the owner's eye, and probably a look at why tuft structure is lost under alpha-blended coverage, before it becomes the default.
