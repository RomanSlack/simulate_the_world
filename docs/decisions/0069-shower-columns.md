# ADR 0069. Shower columns in the advancing front

**Status** Proposed

**Affects** clouds and apps/stw

## Context

The walking preset can start with a wet surface and falling rain before the storm reaches the observer. The local rain resolve applies extinction across 10 km, including rays where the volumetric storm has already scattered the light. The regional sounding uses its lowest layer for falling precipitation.

## Proposal

Start the wet Wasatch preset 900 seconds into the existing cloud simulation. Preserve the forecast start and solar time. Sample the middle shelf's advected coverage field for the falling column. Trace a drop back along the velocity difference between layers over its fall time. Use the same density for terrain shadows. Weak shafts terminate higher. Inside this front taper the contribution of local rain mist with distance and fade local precipitation inside the source layer.

The 5.8 m/s drop speed follows the existing player rain model. The shear path assumes a linear change in wind with altitude. This is a visual model, with no measured humidity profile or precipitation mass budget.

## Checks

Inspect both sides of the front, ground, ascent and the cloud deck. Compare optical depth and ice fraction across footprint sizes. Run the walking and descent timings separately. Reject detached shafts, precipitation above the source layer or a persistent screen-space veil.
