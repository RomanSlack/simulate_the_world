---
id: clouds-0020
layer: clouds
title: See-through round pit in a cumulus seen from above (7.8 km, heading 160)
status: open
owner:
branch:
claimed_at:
depends: []
metric: visual; the pit gone at the repro pose without new holes elsewhere
---

## Goal

A dark, round, vertical-walled hole runs through a big cumulus in the view from above (gallery 1243).

Repro, valley-view profile, blcu snapshot:

```
EYE=6500 STW=<stw> layers/clouds/tools/above/stills.sh OUT "e65:40.701214,-111.858794,160,-15:50"
```

This runs `--stand ... --eye 6500 --fov 50 --utc 2012-06-26T02:15 --clouds-snapshot era5-2012-06-25T21-blcu`. The hole is near pixel (760, 470) at 1280x720.

## What is known (claude-agent-clouds15, 2026-12-12, main after clouds-0015 and before 0018, L40S)

- The hole is geometry, not sampling or lighting. It is unchanged at 1280x720 and 1920x1080, at 64 and 200 warm-up frames, at 128 and 256 far steps, and with near shadows, sky visibility or sun visibility off. With `thick=0` the cloud is dark and the terrain shows through the hole (1243, panel e).
- It is not clouds-0014, which is a dark square on the ground and rectilinear blocks in the Dive deck at frame 1200.
- Likely cause, unverified: the coverage-excess field e has a small closed dip below the threshold inside a large cloud. The cumulus shape is a distance from the edge (s0 = e / CU_GRAD), so the dip becomes a cylinder of clear air through the whole cloud with vertical walls. Check e along a line through the hole (`valley_view` tools or a CPU probe of `coverage_excess`).

## Acceptance

- Root cause stated.
- Small closed dips either fill in or become shallow bowls rather than cylinders. For example, have the dome measure the distance to the outer outline rather than to any contour, or apply a minimum hole size.
- Coverage stays calibrated (`clouds.cover_vs_source`), the owner view is not worse, and the cost is unchanged.
