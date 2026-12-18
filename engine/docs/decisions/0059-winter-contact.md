# ADR 0059. Walking surface continuity and shadow residency

**Status** Proposed
**Date** 2026-12-13
**Affects** terrain, grass, snow-ice, lighting-gi, weather, apps/stw

## Context

A walking replay exposed terrain skirts, broken thin stems and weak snow relief. With a stationary camera, the ridge changed even while all 95 planned local height pages were resident. The horizon generator loads other height pages into that same pool. A march can immediately find finer data or a blocker across the page boundary.

## Proposal

Request the next level just before the walking split, within the current request limits. Compute blade coverage perpendicular to the projected stalk. Carry exposed tuft density in unused drift channels. Apply the derivative of snow height in metres using 256 lattice units per metre. Keep the two airborne populations on the weather pass's existing advected modes. Preserve the pack solver as the authority for available mass.

Use the fourth height-directory component for the one-based frame of upload. The live feed advances once per sun frame. Untimed uploads and history-free views retain full visibility weight. Blend new local shadows over 24 frames against settled terrain. During a horizon fade evaluate outgoing and incoming local visibility on their respective grids. This temporarily adds marches. No new texture, random decision or global blur.

## Alternatives and limits

Removing the local march hid the abrupt change but lost self-shadowing. Stabilizing sample phase alone did little. A temporal image filter risks smearing grass and moving shadows. The proposed fade is measured in frames, so elapsed time varies with frame rate. Multiple simultaneous grid changes can outpace it. Recheck on long flights, pool resets, other elevations and a second site. The two short replays do not establish the Dive budget.
