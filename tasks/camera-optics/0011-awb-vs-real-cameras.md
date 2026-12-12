---
id: camera-optics-0011
layer: camera-optics
title: Auto white balance vs what real cameras applied (vv014, vv003, vv010, vv002)
status: claimed
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-11
depends: [camera-optics-0010, atmosphere-0014]
metric: implied camera WB gains vs engine AWB gains; vv014 vegetation b/r vs photo
---

## Goal

forest1 found that at vv014 the engine AWB gains (0.898 / 1 / 1.112) multiply b/r by 1.24. Engine vegetation b/r is 0.76 before AWB, which matches the photo's 0.75, and 0.96 after it. Lead's hypothesis: our AWB is grey-world-like and pushes warm frames blue, which real cameras (illuminant estimation clamped toward daylight) do not do. Tasks:
- Check what our AWB does.
- Measure the gains real cameras applied in vv014, vv003, vv010 and vv002, and compare them with ours.
- Fix the AWB model if it is wrong.

Gates: grey card neutral within 2% under the sun; vv014 green b/r within 0.05 of the photo; the Dive and orbit_shots_check unchanged in space.
