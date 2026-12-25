---
id: plant-motion-0005
layer: plant-motion
title: Shadows of swaying trees move smoothly, not in 25 cm steps
status: open
owner:
branch:
claimed_at:
depends: [plant-motion-0001]
metric: plant-motion/shadow_step
---

## Goal

Near the camera, ground under a swaying tree changes brightness in single frames. Seen at 40.625025,-111.783863,0,-8 with `STW_WIND=5,-3` (right side of the picture, about once a second), never in the windless run. Likely cause, from reading the code: the tree sun map stores each 25 cm texel as hit or not, and `direct_visibility` in `apps/stw/shaders/app.slang` blends only 2 by 2 texels, so one twig entering a texel switches the whole patch.

## Context

Things to try: a finer map for the first 30 m around the camera, or a short average over time of the map in world space. A wider filter alone also blurs shadows that stand still.

## Finding, 2026-12-25 (swarm/wind-rule3, from reading, nothing rendered)

- The cause is as suspected, but the picture is of older code. ed4c8505 read only the 25 cm map, through the 2 by 2 blend of `direct_visibility`. A depth texel is hit or empty, so a twig that crosses into one switches up to the whole direct light of a patch in one frame. Neither texel snapping nor a cached map takes part: both maps are drawn again every frame with the sway of that frame.
- The swarm branch has replaced this lookup since (ADR 0135, `layers/trees-broadleaf/shaders/plant_sun.slang`). A second map with 2.7 cm texels covers about 5 m behind to 39 m ahead of the camera and blends out by 44 m, and every texel is weighed for the size of the sun. Broadleaves, conifers, shrubs and dead wood all cast into it. There a switching texel is a tenth as wide.
- Past that range the 25 cm map remains, with a kernel of at least half a texel: one texel still carries up to 95% of the light at its centre. A radius of at least 1 texel would lower that to 29% but soften still shadows too, which this task forbids. So it needs a picture first.
- Next: the same clip on the merged branch with `STW_TREE_SUN_NEAR=0` and without. If the step is gone near the camera, narrow this task to the range past 39 m.

## Acceptance criteria

- One pixel row over time at that place shows no patch that switches in one frame.
- Shadows in a windless scene are as sharp as before.
- Cost of the shadow passes given before and after.
