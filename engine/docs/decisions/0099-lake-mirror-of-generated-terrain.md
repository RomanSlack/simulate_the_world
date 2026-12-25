# ADR 0099: Still lakes mirror the generated terrain, on and off screen

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** water-lakes; one call in `apps/stw`

## Context

A mountain lake seen from its shore mostly shows the mountain above it. The lake pass could only copy what the frame already held, and that was behind an opt-in flag, so by default Lake Blanche reflected plain sky: a flat blue sheet. Looking down at the water, where the mirrored ridge is above the frame, the screen can never supply it.

The regional lake raster has cells of about 92 m, so the distance to the shore was wrong exactly at the bank. The shelf started metres deep and the shallows were teal instead of clear.

## Decision

1. Scene reflection is on by default (`STW_LAKES_SCENE=0` turns it off).
2. A worker thread casts a panorama (2048 x 384, azimuth by elevation up to 1.25 rad) of the generated terrain from one point on the water ahead of the camera. It stores albedo, inverse distance, normal, sun visibility and cover, not light, so the shader relights it with the current sun and sky. A water pixel corrects for its own position with four parallax steps.
3. Order of sources for a mirrored ray: the screen, then the last higher view, then this panorama, then sky. Each hands over with a fade.
4. The same worker builds a 512 x 512 shore distance map with 1.25 m cells from drawn terrain heights. The shelf depth, the visible bottom and its silt and weed come from it. Outside the window the raster still applies, with a fade.
5. Tarns are sheltered from the cell wind (Markfort et al. 2010) and waves die below a threshold wind (Kahma and Donelan 1988). Unresolved ripples are drawn as planet-fixed strokes one or two pixels tall, instead of averaged into a blur.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Planar reflection (draw the scene again) | Costs a second geometry pass for every lake in view |
| Hardware ray tracing | The terrain has no acceleration structure yet; it would also mirror trees off screen. The better long-term answer |
| Only the screen | Nothing to show when the viewer looks down at the water |

## Consequences

- The panorama holds terrain only. Trees above the frame are missing from the mirror; a brightness fit against the drawn scene corrects tone, not shape.
- One panorama serves one lake. A second lake in view uses the same one.
- Moving to a new anchor swaps the map in one frame.

## How we would know we were wrong

The mirrored skyline differs from the drawn one by more than the ripples hide, or the swap is visible in a slow walk along the shore.
