# ADR 0066: Flight above mixed-phase clouds

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** clouds, apps/stw, Wasatch launcher

## Context
Flights 19 and 21 showed a nearly uniform surface below the camera. The winter profile varied density under a fixed upper boundary.

## Decision
Use filtered billows to vary the mixed-phase envelope. Keep the CPU and GPU evaluation aligned. Read the existing cloud column to choose a flight altitude above the dominant deck. Keep ordinary launches unchanged.

## Alternatives considered
Changing the camera alone leaves the same flat top when flying back to the front.

## Consequences
Measure march cost in flight. Check the ground view because sunlight crosses the same density field.

## How we would know we were wrong
Reject if fast flight flickers, integrated extinction changes excessively or the near-ground view loses its storm.
