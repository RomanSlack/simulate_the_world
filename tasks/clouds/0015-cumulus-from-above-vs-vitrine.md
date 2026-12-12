---
id: clouds-0015
layer: clouds
title: Cumulus seen from above at golden hour, compared with vitrine and real photos
status: claimed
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
