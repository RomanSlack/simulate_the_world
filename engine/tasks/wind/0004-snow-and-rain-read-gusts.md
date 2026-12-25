---
id: wind-0004
layer: wind
title: Falling snow and rain read the shared gusts
status: open
owner:
branch:
claimed_at:
depends: [wind-0001]
metric: wind/consumers
---

## Goal

Snow and rain in the air still use the older pulse. Read `wind_velocity` instead, so that a gust that bends the grass also drives the flakes.

## Acceptance criteria

- A clip in which a gust reaches flakes and grass at the same place and time.
- With the clock paused two frames are the same.
