# ADR 0076 Travelling crown response

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw, weather, trees-broadleaf, trees-conifer/stand

## Context

The tree pass gives every tree the same wind vector. Flexibility varies but neighbouring stems peak together. Independent per-tree noise would disconnect crowns from grass and make neighbouring levels of detail disagree.

## Decision

Reuse the three ECEF waves travelling with 65 percent of the integrated surface wind in grass. Pass two four-float rows containing phase and gain per axis to both tree shaders. Reduce phase at the camera in double precision. For each component of angular frequency w, apply a first order response with time constant 1.15 s. With a decreasing phase the lag contributes +atan(w tau) and the gain scales by 1/hypot(1, w tau). This is exact at steady wind and an instantaneous approximation during direction changes.

Sample at the instance base for both foliage and bark, in both depth and visible passes. Approximate the root under each measured canopy vertex using its ground height, and at the terrain sample in the analytical stand. Preserve the common bend direction, zero displacement at the base, and the statistical crown distribution. Gains are tuning estimates.

## Consequences

Two additional uniform rows per pass and three sines per evaluated sample. No history buffers. The analytical sample differs from the exact root, especially on oblique rays. Test camera shifts, replay, still air, and view-dependent handover before acceptance.
