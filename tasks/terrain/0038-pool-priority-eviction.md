---
id: terrain-0038
layer: terrain
title: Cluster pool eviction by screen-space usefulness when the pool is full
status: open
owner:
branch:
claimed_at:
depends: []
metric: ancestor stand-ins after --warm 400 at bench/mountains views and narrower lenses (0 target); terrain p99
---

## Goal

When the cluster pool (131,072 slots, about 98k usable above FREE_TARGET) is full, eviction only takes slots unused for EVICT_AGE frames. Every drawn cluster is used every frame, so requests for the far faces get no slot and their nodes stay drawn by coarse ancestors indefinitely. Measured at vv001 before geology-0014: 94k drawn, 14.9k stand-ins, unchanged at --warm 1500.

geology-0014's incidence-aware split resolved the four scored views (vv001 89.3k drawn / 0 stand-ins), but vv001 still fills 89k of about 98k usable slots: a narrower lens, a larger frame or a lower eye can starve again.

## Plan

When requests are pending and the free list is empty, evict drawn leaves whose loss costs the least on screen (projected cell size times the incidence factor g, smallest first, never within the near ring), so the far faces' coarser requests win. Their parents then draw them as fallbacks (existing path). Avoid ping-pong: hysteresis on the usefulness threshold.

## Acceptance

- 0 stand-ins after --warm 400 at vv001, vv009, vv014 and the owner view, also with a test lens at 1.5x vv001's focal.
- No pop regression (pop gate), CPU/GPU compare exact, terrain p99 not worse.
