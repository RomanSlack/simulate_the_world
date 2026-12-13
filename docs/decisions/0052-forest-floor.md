# ADR 0052. Forest debris and undergrowth on the existing ground passes

**Status** Proposed
**Date** 2026-12-13
**Affects** ground-litter, grass, apps/stw

## Context

At eye level the same coarse gravel covers open ground and the soil at
a tree collar. There is no intermediate structure below the canopy at the
Blanche study stand. See [evidence and limits](../../layers/ground-litter/README.md).

## Decision

Study this with STW_FOREST_FLOOR=1. Reuse the 16 root contacts from ADR
0046 and the same terrain and wetness grids as the grass pass. The integer
grass lattice supplies separate candidates where grass profiles are absent.
Use one existing bucket for strips around fallen boles, herbaceous leaves,
sedges and short shrubs. Keep grass counts, wet masks and snow drift
generation independent of the extra candidates. Fine litter is an
analytic surface on exposed sloping ground. Keep the camera position's
fractional metre separate from the integral ECEF address to resolve small
debris without losing precision.

## Alternatives considered

A second geometry pass would need another placement window and shadow
interface. A material alone lost parallax underfoot. Sharing an existing
draw gives a bounded study before introducing a persistent mortality map.

## Consequences

The present study estimates habitat from the closest active trees and has
no historical mortality records. A tree behind the eye can leave the
contact list. Longer term use a persistent stand-density and disturbance
field with shared ancestry for snags and deadfall. The screen-space contact
term cannot give a shadow from a limb outside the view.

## How we would know we were wrong

Reject visible floating stems, wet-channel crossings or appearance
changes while the camera rotates in place. Require stable coverage over
a second stand, calibrated log volume by forest type and a reference
machine timing before enabling by default.

## Candidate amendment, standing forest density

With STW_FLOOR_DENSITY=1 and the study on, observe ADR 0026's public
HandoverSlot before Stand consumes it. Splat the 4 m conifer crown cells
onto nearby ECEF lattice vertices. Use a 16 cubed grid of bytes and one
camera offset vector in the existing resolve and grass frame uniforms.
Pass the new 4,112 byte Woodland value through GrassFrame. Occupancy
is independent of the selected stem contacts. Those still ground the
nearest wood and suppress intersections. Watch the cost of larger
uniform writes and check overlap when a window changes.
