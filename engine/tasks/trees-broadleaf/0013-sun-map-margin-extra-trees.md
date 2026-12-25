---
id: trees-broadleaf-0013
layer: trees-broadleaf
title: Give conifers the same 3 m sun map margin as broadleaf trees
status: open
owner:
branch:
claimed_at:
depends: []
metric: conifer shadows missing at the picture's edge in a slow pan (count, target 0)
---

## Goal

A conifer's shadow stays in the picture as long as a broadleaf tree's does.

## Context

Found by reading the code, not seen in a picture yet. Also noted by the perf follow-ups of 2026-12-25 (point 7).

`TreesBroadleaf::set_frame` (`src/pass.rs`) computes `let casts = in_shadow(ecef, r + 3.0)`. The 3 m cover wind sway and the map's filter. The extra trees (`ExtInst`, drawn by `trees-conifer`) get `casts: in_shadow(ecef, r)` instead. The line with the plain radius (d143117c, 21:43) is older than the margin (1401f52c, 22:12). Conifers therefore leave the sun map up to 3 m earlier than every other tree, and a shadow at the picture's edge can vanish while it is still visible.

## Fix

In the `ExtInst` pushed by `set_frame`: `casts,` instead of `casts: in_shadow(ecef, r)`. This also saves the second test per tree.

## Acceptance

- A slow pan past conifers at low sun: no conifer shadow vanishes inside the picture. Compare before and after, same pod.
- `trees_conifer.shoots_sun` time before and after. The list grows only by trees within 3 m of the limit.

## Notes

`port-conifers` adds a field to the same line (`form`): merge by hand.
