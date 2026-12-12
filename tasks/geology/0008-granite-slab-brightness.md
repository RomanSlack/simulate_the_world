---
id: geology-0008
layer: geology
title: Bright granite slabs on the Wasatch faces (valley views vv009, vv001)
status: review
owner: claude-agent-forest1
branch: geology/0008-granite-slab-brightness
claimed_at: 2026-12-12
depends: [geology-0004]
metric: bench/mountains vv009 and vv001 Y_p95 ratio (render / photo), target 0.9-1.1
---

## Goal

The valley photos' brightest mountain pixels are bare granite and quartzite slabs (Little Cottonwood stock at Twin Peaks / Broads Fork in vv009; Olympus quartzite in vv001). The live engine's rock is brown-grey and its contrast comes from shading, not albedo: vv009 Y p95 0.282 vs photo 0.380 (0.74), Y p5..p95 also low; vv001 p95 1.08 but chroma and pattern off.

## Context

Scorecard: `bench/mountains/run.sh vv009 NAME` (docs/goals/valley-mountains-vv009.md, valley-view-0004). Contact sheets: gallery/2026-12-12/1345, 1347. Haze at range is a separate gap (atmosphere agent); measure the slab gap on the near bins (9-16 km) and on Y p95 / p95-over-p5, not on mean chroma, so the two do not get confused. Rock albedo should come from measured data where possible (lithology map, NAIP or Landsat reflectance over mapped bare rock), not hand tuning.

## Acceptance

- vv009 and vv001 Y_p95 ratio within 0.9-1.1 and Y_p95_over_p5 within 10%, without pushing Y_p50 past 1.1.
- vv014 rock scores (valley-view-0003) do not regress.
- Gallery side-by-side; frame budget unchanged (L40S).

## Result (forest1, 2026-12-12): decomposed, no rock change needed

Measured before fixing, as the lead asked (`layers/geology/tools/slab_gap.py`, arms with `slab_arms.sh`, numbers in `layers/geology/experiments.jsonl`). Shares of vv009's ln Y p95 gap (ratio 0.70):

| Source | Share | Evidence |
|---|---|---|
| Frame exposure | about 79% | render / photo luminance on the photo's sky just above the ridge 0.73 to 0.75 (haze1: 0.73); every pixel scales with it |
| Sunlit-slope shading | about 0 | sun el 67.5; the photo's top 5% at cos i 0.87 vs region 0.89 |
| Rock end members | at most the 7% residual | x1.6 / x2.2 arms: p95 0.70 / 0.94 / 1.17, linear; exposure-matched needs s about 1.12 |
| Coverage, field v21q | 0 measured | v21q arm unchanged (0.929 vs 0.930); an all-rock top 5% could add at most 10% |
| Lower-slope albedo v5 (rock1) | 0 | v5 arm unchanged |

With ADR 0035 amendment 1 (exposure-matched headline), the acceptance numbers are met without a rock change: Y p95 ratio vv009 0.95, vv001 1.03; p95/p5 within 10% (1.04, 0.95). vv001's p50 (1.16) and flat contrast (0.70) are the dark side (rest and haze), not rock. Bare granite coverage (f at Lone Peak) is geology-0010 (terrain5); re-run the arms when it lands.
