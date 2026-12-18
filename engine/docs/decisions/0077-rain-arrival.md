# ADR 0077 Local rain arrival

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** clouds, apps/stw

## Context

The rain preset uses a regional footprint hundreds of kilometres across. A flight west of the shelf can still encounter rain and wet ground under clear skies.

## Decision

Expose the low-layer leading-edge weight from the clouds layer at a single ECEF observer. Match the shelf advection, oblique fall trajectory and folds in the density shader. Evaluate at the cloud frame time. Gate the local rain override before computing beam loss, material impacts and falling drops. Suppress carried surface wetness ahead of the moving edge. Leave forecast events and snow controls intact.

## Alternatives considered

A fixed longitude gate would ignore wind and folds. A GPU readback would introduce lag. Sampling the full shaft extinction would allow virga but would change the selected intensity even behind the front.

## Consequences

The CPU expression needs to track the shader. The transition represents the advancing rain envelope. Subcell holes within that envelope are still unresolved. The preset retains its chosen rain rate in the wet interior.
