# ADR 0075 Local terrain shelter

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw, grass, shrubs, weather

## Context

Local slope misses a ridge blocking airflow above flat ground. Scaling the entire scene by exposure at the eye moves the shelter with the camera.

## Decision

Use a bounded S2 height window around the viewer. Estimate shelter from the largest positive upwind grade at several fetches. Interpolate the same speed fraction at grass clumps, shrub rays, tree shedding sites and loose material sources. Pass two camera-relative ECEF projection rows followed by 64 row-major samples to grass and shrubs. Taper shelter before the window ends. Keep the shared velocity integral for airborne travel so shelter changes cannot jump existing particles.

## Alternatives considered

Per-blade terrain queries multiply work at close range. A fluid solver needs boundary conditions and a separate budget.

## Consequences

This is a local exposure heuristic. It leaves upper-air winds, tree crowns and precipitation trajectories unchanged. Check the grid shift, calm, reversal, and CPU and GPU costs. Reject a visible jump or projected grid pattern.
