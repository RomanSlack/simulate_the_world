---
id: camera-optics-0010
layer: camera-optics
title: Quantify "everything is so dull" against the photos, split scene vs camera, fix the camera part
status: claimed
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-11
depends: [camera-optics-0003, camera-optics-0009, terrain-0018]
metric: display chroma and local contrast by region vs the matched photos
---

## Goal

Owner feedback (2026-12-11): "everything is so dull in all these". Measure "dull" against the matched photos (vv014 at its solved pose, the owner view against vv007, and vv003, vv010, vv002 from 0003), in radiance and in display:
- global contrast (p95/p5) and local contrast at 2 to 64 px;
- saturation and chroma by region (sky, vegetation, rock, shade);
- sky saturation (the photo sky is about 8 b* bluer: is that a polariser, AOD or our sky model?);
- black level and flare.

Split the gap into scene and camera. Scene parts go to their owners through the lead, with numbers. Camera parts are fixed here (tone-curve contrast, chroma handling in DoRF, a meter that lifts dark scenes by 1 stop). Every change keeps the Dive and orbit_shots_check. Gallery: engine | photo side-by-sides.

## Acceptance

- A table per view and region: photo vs engine, display and linear, with the split stated.
- Camera changes reduce the display gap on held-out views (not on views that were used to tune them), and pass orbit_shots_check.
