# ADR 0065: Live flight and clock changes

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw, snow-ice and the Wasatch launcher

## Context
Switching the sun across a UTC half-day rebuilt the same 20130201T1500 field in flight test 14. The main thread stalled for 2.98 seconds.

## Decision
Expose the existing nearest-field selection separately from raster loading. Use the selected timestamp in the seasonal cache key. Keep the date tolerance. Aircraft controls and temporary precipitation overrides live in the app.

## Alternatives considered
Pinning winter data would break date changes. Loading every candidate raster to compare IDs wastes memory.

## Consequences
Hourly key checks scan a small directory. A different field still requires a rebuild.

## How we would know we were wrong
Revisit if a reused key selects different data or hourly scans cause measurable stalls.
