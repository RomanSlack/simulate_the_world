---
id: wind-0002
layer: wind
title: No jump when a storm event starts
status: review
owner: fu-grass
branch: swarm/fu-grass-3
claimed_at: 2026-12-25
depends: [wind-0001]
metric: wind/field_step_at_event
---

## Goal

The mean wind steps from the breeze to the storm's in the first second of an event, and its integral (`travel_m` in `apps/stw/src/engine.rs`) changes source, so the whole gust pattern jumps. Blend the mean over about a minute and integrate the blended mean. Agree the change with `weather`.

## Acceptance criteria

- Unit test: the field at a fixed point changes by no more than 0.5 m/s between two frames 20 ms apart anywhere in a storm run.
- The same second still gives the same field in every run, also when the clock is set straight to it.
