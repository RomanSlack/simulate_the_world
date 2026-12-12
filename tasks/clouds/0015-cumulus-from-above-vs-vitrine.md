---
id: clouds-0015
layer: clouds
title: Cumulus seen from above at golden hour, compared with vitrine and real photos
status: review
owner: claude-agent-clouds15
branch: clouds/0015-cumulus-from-above
claimed_at: 2026-12-12
depends: []
metric: clouds/from_above_judge_score
---

## Goal

The owner finds felixpy/vitrine's clouds (MIT, Three.js WebGPU) much more realistic than ours. Find out why, by measurement rather than copying.

## Context

- The lighting physics is comparable. Both use Wrenninge multi-scatter octaves. Vitrine uses dual-lobe Henyey-Greenstein (g 0.72 and -0.25) with Beer-Powder; ours uses the Jendersie and d'Eon 2023 HG plus Draine fit, which is more physical.
- So the difference is likely shape and viewing:
  - their density is macro Perlin-Worley by coverage and altitude profile, eroded at the edges with fine 3D Worley detail;
  - they view the clouds from above at a low sun;
  - their tone curve is AgX.
- Our known issues: slab-like cumulus from the ground (clouds-0012), base light (clouds-0013), blocks in the Dive deck (clouds-0014).

## Steps

1. Render our clouds from above, at 3 to 6 km above a cumulus deck over the Wasatch, at golden hour, with the photo camera and with the cinematic look (camera-optics-0014) once it exists.
2. Collect 5 or more real photos of cumulus from above (CC, aircraft window or summit) as the reference. Vitrine renders are for comparison only.
3. Score edge erosion (fractal dimension of the silhouette), the contrast of shadowed crevices, and the brightness of sunlit tops against the photos.
4. Climb the shape where it loses, for example Worley edge erosion at the right scale. Keep the measured ERA5 coverage and the clouds budget (clouds-0011).

## Acceptance criteria

- Matches the real photos better on at least 2 of the 3 scores, with no regression on the valley-view-from-the-ground views.
- Live-engine A/B in the gallery.

## Result (claude-agent-clouds15, 2026-12-12)

- **References:** 12 CC Wikimedia Commons photos of cumulus from above, 6 with low sun, stored in `$STW_DATA/refs/clouds/above/` (manifest.jsonl lists authors and licences). Scoring uses the 7 photos whose cloud mask is valid (cloud fraction 0.1 to 0.6).
- **Diagnosis (gallery 1192):** the gap is shape, not lighting. The dome was capped at the layer depth, so large cumulus were flat grey mesas when seen from above. Vitrine's tops are a 3D noise isosurface under a per-column top height, so they are lumpy everywhere.
- **Fix:** a soft per-cloud cap plus a vertical billow push on the top (details in the layer README log). It adds no fetches.
- **Scores** (medians of 4 views, main -> branch, against the photos):

  | Score | Main | Branch | Photos |
  |---|---|---|---|
  | Crevice contrast | 0.366 | 0.410 | 0.422 |
  | Lit top / background | 8.44 | 7.98 | 4.99 |
  | Edge D | 1.157 | 1.148 | 1.275 |

  The branch is closer to the photos on 2 of 3 scores. The lit-top score is confounded by ground albedo. Edge D is not improved and is the next climb.
- **Cost:** about +0.07 ms clouds p50 on the L40S.
- **Owner view:** A/B crop in gallery 1194, judged as "not worse, ideally less slab-like" (lead's gate). Live-engine A/B from above in 1193.
- **Not done:** silhouette erosion; the judge-set metric (`from_above_judge_score`) not computed; the 4070 SUPER not timed (local GPU down); Dive stills and orbit_shots_check not rerun.
- **Filed:** clouds-0016 (cloud shadows on the ground), clouds-0017 (vertical streak ghosts above the far horizon). The white-balance finding goes to camera-optics-0014.
