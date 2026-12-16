---
id: camera-optics-0015
layer: camera-optics
title: Photo signature (MTF, CA, noise, glare, JPEG) and an opt-in photographer's look
status: claimed
owner: agent-camera-optics-0015
branch: camera-optics/0015-photo-signature
claimed_at: 2026-12-12
depends: []
metric: photo-vs-render classifier accuracy on image statistics (lower is better), camera_optics GPU ms
---

## Goal

The owner: the live Valley View "looks realistic but not like a photo". Measure what separates our frames from real photographs at the image-statistics level (edge MTF, band energy, noise power, lateral chromatic aberration, vignetting, JPEG/demosaic signature, veiling glare, tone and saturation response), rank the gaps by how much they move a photo-vs-render classifier and a no-reference score, and close the top ones in camera-optics as physically parameterised camera models, each with its own flag, on by default for the camera observer.

Lead addition: an opt-in photographer's grade `--look photo` (after github.com/Leonxlnx/watershed post.frag), physically grounded where possible (glare from the lens PSF, vignetting from a lens profile, grain from the sensor), creative parts labelled as grade choices. Out of scoring (ADR 0035). Available in tools/valley-view-live.

## Acceptance criteria

- Statistics table photos vs renders (before / after), exposure-matched (ADR 0035 amendment 1).
- Classifier accuracy and per-feature importance before and after.
- camera_optics group within its 0.4 ms slice (L40S timing labelled).
- Gallery: 100% crops photo / before / after on ridgeline, sky, foreground; owner view and golden hour off / cinematic / photo.
- Scoring path stays camera-neutral where ADR 0035 requires it; camera choices labelled.
