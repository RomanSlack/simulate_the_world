---
id: wetland-0001
layer: wetland
title: Reeds take the shared wind and write vis.motion
status: open
owner:
branch:
claimed_at:
depends: []
metric: tflick against a supersampled reference (`layers/wind/tools/clip.sh`) at a marsh pose in wind
---

## Goal

Cattail, bulrush and sedge move with the same gusts as the grass beside them, and TAA knows how they move.

## Context

`wetland.geometry` (`src/pass.rs`, `GEO_COLOR`) draws swaying blades into `vis.depth` and three textures of its own, but not into `vis.motion`. ADR 0100 (Proposed) asks every pass that draws moving geometry to write it; grass, flowers, near shrubs, broadleaf trees and conifer shoots do. TAA therefore takes a swaying reed as still.

The sway itself is a private sine (`shaders/wetland.slang`, `blade`, `gust`): 1.7 rad/s, the same direction of travel whatever the wind, and a jump every 2,048 s where its clock wraps (found by the test-wind agent, 2026-12-25, by arithmetic).

Size, estimated from the code and not rendered: a 2 m reed in 8 m/s wind swings about 5 cm to each side at the tip, up to 9 cm/s. Seen from 3 m at 1080p, 60 degrees and 60 FPS that is about half a pixel per frame, so expect a small gain up close and none far away.

## Work

1. Give `FrameU` and `WetlandFrame` the shared wind rows (`stw_wind::FieldRows`), include `plant-motion/shaders/sway.slang`, and replace the sine with `wind_pair`, which gives this frame's air and the last one's.
2. In `blade`, integrate the stem twice, with the two winds, and set `motion = object_motion(view_proj, now, before)`, both positions relative to this frame's camera.
3. Add `MOTION` to `GEO_COLOR` (`clear: None`) and `MOTION_FORMAT` to the pipelines of that pass, without blending. The ground pipeline of the same pass writes 0.

## Acceptance

- No jump of the reeds across a multiple of 2,048 s of world time (two frames on either side).
- At a marsh pose with wind, tflick is no worse with `vis.motion` than with `STW_TAA_MOTION=0`, and the time of `wetland.geometry` grows by at most 10%.
- Still air: picture as before.
