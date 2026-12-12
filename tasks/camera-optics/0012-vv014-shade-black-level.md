---
id: camera-optics-0012
layer: camera-optics
title: vv014 shade too light and blue, too much path in-scatter or a camera black point?
status: claimed
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-12
depends: [trees-conifer-0021, camera-optics-0009]
metric: darkest-shade / reference radiance ratio, engine vs libRadtran vs photo
---

## Goal

forest1 (trees-conifer-0021) found that at vv014 aerial path radiance supplies 79% of the blue in the shade. The engine's darkest pixels are L* 12, b* -16, close to path alone at L* 10, b* -17. The photo's darkest 1% are L* 4.8 and neutral.

Test with exposure-independent ratios (darkest shade over a reference radiance) in the engine, in libRadtran (slant path to the face, the day's AOD, black target) and in the photo (DoRF-linear). Then decide between an atmosphere fix and a camera black-point or flare model. If the camera has a black-point offset, check other photos (vv003, vv010 shadows) before changing anything.
