---
id: ai-0004
layer: ai
title: Offline spike, learned finishing pass from engine G-buffers to photos
status: deferred
owner:
branch:
claimed_at:
depends: []
metric: valley-view/mountain_score_heldout
---

## Goal

Test the owner's state-to-pixels direction (docs/research/09-state-to-pixels-neural-renderer.md) offline: does a small network that takes the engine's G-buffer and render, and outputs a frame, move held-out views closer to real photos than the plain render, without flicker or invented structure, at a cost the frame can pay?

## Context

- Deferred until there are enough pose-matched pairs. Today: vv014 plus the valley set being solved (vv009, vv001). A first useful spike needs roughly 10 or more matched photos with masks.
- From now on, every pose-matched reference should also save the engine G-buffer (depth, normal, albedo, material and cover ids) and the render at that pose.
- Offline only. No engine use without an ADR amending hard rule 1.

## Acceptance criteria

- Held-out photo scores (the vv014 and valley scorecards) beat the plain render on the same views.
- Temporal error on a slow pan, and edge and feature agreement with the G-buffer, show no flicker and no invented structure.
- A measured or well-estimated inference cost on the 4070 SUPER at 1080p, compared with the shading it would let us drop.
- Result written up in docs/research/09 with numbers, including a negative result if that is what it is.
