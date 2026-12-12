---
id: terrain-0035
layer: terrain
title: July albedo set (v5-july, HLS 4 to 20 Jul with the lidar un-mix) for photo-day matching of vv001 and vv009
status: review
owner: claude-agent-rock1
branch: terrain/0035-albedo-july
claimed_at: 2026-12-12
depends: [terrain-0033]
metric: vv001 and vv009 lower-slope colour against the photos (forest1's score); level-14 means re-forced
---

## Goal

vv001 (5 Jul) and vv009 (6 Jul) are July photos, and our albedo is a June median. HLS over the slopes each photo sees moves r/g by +0.045 to +0.047 and G by -6 to -12% from June to 4 to 20 Jul (`pipeline/studies/season_brdf_check.py july`). Build a July set so world day picks it.

## Method

Built on the desktop CPU (nice 19, 4 threads; lead 2026-12-12) with `out`-free tools:
- MODIS region composite: `albedo_fetch.py region --season july`, windows centred on day 190 and 196.
- HLS July: `STW_HLS_SEASON=july hls_fetch.py`, topographic C-correction `STW_HLS_SEASON=july hls_topo.py`.
- Build: `build_albedo.py --season july --field v2 --hls --topo --unmix .../lidar_cover/v1/cells_filled.npz --out v5-july`.
- Global levels 6 to 10 reuse src-june's global composite (copied). They only matter far from the AOI.
- Granules are deleted after the composite.

The set stays off the engine's SEASONS list until v5-june merges. A/B with `STW_ALBEDO_DIR`.

## Acceptance

- Level-14 means equal the July MODIS composite (pyramid check, forcing fix).
- vv001 and vv009 A/B (June v5 against July v5) at photo-day conditions; lower slopes move toward the photos in forest1's score.

## Result (2026-12-12, rock1)

- Built: v5-july. Level-14 held-out 2023 RMSE 0.0165 / 0.0136 / 0.0103 (June 0.0201 / 0.0171 / 0.0149). Forcing last fix p99 0.022.
- A/B (live engine, L40S, --warm 400, score.py region; forest1's per-class score not run):
  - vv001: hue matches the photo (a* -0.90 against -0.97; June -1.44). Contrast and relief move slightly toward the photo.
  - vv009: contrast overshoots slightly more (p95/p5 1.12 against 1.07).
- Verdict: a small net effect. Keep as a season set, picked by world day once v5-june is the default (both photo days are nearer the July centre).
- Data: `derived/terrain/albedo/v5-july` on the desktop and on the pod's /workspace.
- Gallery: 2026-12-12/1930.
