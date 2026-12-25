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

## Acceptance criteria

- One pixel row over time at that place shows no patch that switches in one frame.
- Shadows in a windless scene are as sharp as before.
- Cost of the shadow passes given before and after.
