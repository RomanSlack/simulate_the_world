---
id: wind-0003
layer: wind
title: Show windy ridges and calm hollows in the live engine
status: open
owner:
branch:
claimed_at:
depends: [wind-0001]
metric: wind/ridge_hollow_ratio
---

## Goal

Exposure and shelter are only covered by unit tests. Find a ridge and a hollow within one view that both carry grass or trees, record both, and compare how much they move.

## Acceptance criteria

- A clip where plant motion on the ridge is clearly larger than in the hollow, with the frame-to-frame change of both given against a calm run.
- The speed-up is compared with Jackson and Hunt (1975) for that hill's height and half length.
