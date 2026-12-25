---
id: wind-0002
layer: wind
title: No jump when a storm event starts
status: open
owner: fu-grass
branch:
claimed_at:
depends: [wind-0001]
metric: wind/field_step_at_event
---

## Goal

The mean wind steps from the breeze to the storm's in the first second of an event, and its integral (`travel_m` in `apps/stw/src/engine.rs`) changes source, so the whole gust pattern jumps. Blend the mean over about a minute and integrate the blended mean. Agree the change with `weather`.

## Acceptance criteria

- Unit test: the field at a fixed point changes by no more than 0.5 m/s between two frames 20 ms apart anywhere in a storm run.
- The same second still gives the same field in every run, also when the clock is set straight to it.

## Notes

- 2026-12-25: fu-grass works on this. The prescribed thunderstorm (`--weather storm`, ADR 0110) gives no wind to the plants at all (place-storm, read in the code): once `day::at` returns one, it has to pass through the same easing.
