# ADR 0058. A winter front for the walking controller

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** clouds, apps/stw, weather, grass

## Context

We need an observer in dry, windy air with a settled pack and daylight reaching the valley from the west. A uniform winter deck makes the beam estimate for lofted crystals almost zero even when the sun is clear.

## Proposal

Use an opt-in wasatch-east snapshot. Its low ice curtain, mixed shelf and high shield approach from the east. The GPU march and terrain shadow read the same advancing boundary. The airborne particle pass projects the sun ray to the layer midpoints for a first-order transmission estimate. The CPU approximation omits local folds. The usual snapshots keep their existing beam calculation.

Wind entrainment still depends on available dry snow, wind and slope exposure. Limit flat-ground lift independently of the area a source represents. Fade out oversized plumes approaching the camera. Test other climates and exposed summits before promoting this general transport change.

Use the existing plant snow east and north wind channels to move gusts over the exposed part of grass. Anchor the snow crossing on the terrain mesh because this pass shades snow without moving terrain vertices. This rule would change if the renderer starts displacing the mesh.

## Limits

The imposed front is a regional study. It uses elapsed cloud time since scene load and is not tied to a historical weather analysis. Time of day and the measured snow field use world time. The storm history adds fresh snow locally and prescribes dry wind during the walk. There is no mass transfer from distant curtains into the local precipitation pass when the front catches the camera. It is intended for the pre-arrival interval. A coupled forecast needs a shared space-time precipitation source.
