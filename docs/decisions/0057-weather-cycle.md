# ADR 0057. Couple a local event to clouds and airborne water

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** weather, snow-ice, clouds, apps/stw

## Context

The snow pack already receives liquid precipitation. The airborne pass saw
only the solid rate and the cloud deck stayed constant.

## Decision

Expose both rates and the forcing's solar fraction. With modulate_clouds,
treat the solar fraction as a clearing index for the prescribed deck.
Scale cover and water path in the CPU column and GPU field together.
Use direct density while the weather changes. Drive airborne phase from
the same rates, independent of snow remaining on the ground.

For blowing snow, sample terrain cells and nearby tree contacts. Use a
bounded visual plume budget tied to dry pack and intercepted snow.
Li and Pomeroy (1997) report mean transport thresholds of 7.7 and
9.9 m/s for dry and wet snow in their prairie observations.
[Source](https://research-groups.usask.ca/hydrology/documents/pubs/papers/li_pomeroy_1997.pdf).
Treat these as initial scales. Mountain flow and gust response need calibration.

## Alternatives considered

Separate static snapshots would make the sky jump at every transition.
A prognostic local wind solver needs a larger simulation and validation effort.

## Consequences

This is a local camera study. The deck follows the observer's event weight.
The sun advances in real time while pack history accelerates. The particles
visualize transport without an additional mass debit from the pack.

## How we would know we were wrong

Check rain-only intervals, dry calm endpoints and gusts after snowfall.
Reject clear-sky precipitation, snow rising from bare ground and discontinuous cover.
