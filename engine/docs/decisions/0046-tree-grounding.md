# ADR 0046. Tree contact across terrain levels

**Status** Proposed
**Date** 2026-12-12
**Affects** trees-broadleaf, grass and apps/stw

## Context

Surveyed stems use absolute heights, while the terrain can be a different
surface. An open tube stopping at the elevation of its centre leaves a gap
on its downhill edge. The sun depth pilot also rejects nearby blockers.

## Decision

Evaluate the terrain height at each measured base using the same ground
callback as procedural trees. Keep horizontal position, height and seed.
Extend the basal ring into the slope for both broadleaf and conifer wood.
Use the existing sun depth map to retain nearby blockers on ground pixels
without applying a tighter bias to leaf pixels themselves.

## Alternatives considered

A constant offset for the entire tree moves its crown away from the
measured height. Painted dark discs ignore slope, sun and occluders.

## Consequences

Placement requires additional terrain queries. Check the loading cost,
the transition to distant canopy and motion at the roots. No new contract.

## How we would know we were wrong

Reject if the base visibly slides over terrain, if the change creates
floating roots on a second test slope or if it breaks live pacing.

## Contact light experiment

Propose a read-only output on TreesBroadleaf after set_frame. The closest
16 active stem bases within 24 m carry camera-relative ECEF positions and
radii in metres. Reduce radius to zero at the next omitted distance. This
lets the ground pass approximate sky blocked by the trunk's horizontal
angular width within five radii. It is an approximation for sloped terrain
and uses individual stem centres at local soil level for clumps. No texture or extra pass.
The existing shadow output is on by default when trees are enabled in
this branch. STW_TREE_SUN=0 disables it for comparisons. Check the
reference machine before promoting either change.

## Explicit grass near wood

Pass the same 16 contacts to GrassFrame. Reduce rendered tuft size as
the horizontal distance to a trunk approaches its radius. Apply this
after the snow field is written so an anchor's snow distribution remains
independent of camera distance. Keep hashes, clump counts and the far
canopy unchanged. This approximates competition at the root. It does
not resolve individual wind-blown blade collisions. Check the approach
for changes in size when the contact list turns over.
