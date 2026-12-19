# ADR 0083. Carry unresolved joint shadows into distant terrain

**Status:** Proposed
**Date:** 2026-12-19
**Affects:** terrain, geology, lighting-gi

## Context

[Olympus study](../research/olympus-joints.md). At 5° sun, averaging the
fine shadow mask over 8 m footprints retained a mean absolute 0.546
percentage point difference. The two surfaces have identical L23 data.
A distant shadow calculation using only those heights cannot distinguish
them. The owner wants the same rock to read from the valley to arm's length.

## Decision

Propose a CPU reference experiment first. Use the same fracture field for
geometry and for a table of local sun visibility by direction. For a given
sun direction and footprint, trace each fine receiver to the edge of the
local footprint. Average its direct light including normal, visibility and
material. Compare this with lighting from the coarser representation.
Measure the residual after the existing shadow pass. Never multiply a
second full occlusion term into already shadowed samples.

Test interpolated directions on held-out sun paths and evaluate the error
during approach and retreat. Blend out the residual as the corresponding
occluders become explicit. Keep any production storage format, interface
and budget allocation open until this reference beats current rendering.
The opt-in terrain-0047 page generator changes no shared interface.

## Alternatives considered

Extra geometry at valley distance would increase work for subpixel
features. Darkening albedo would leave the shadow fixed as the sun moves.
One mean horizon per direction loses partial visibility in broken rock.

## Consequences

A shared rock field must distinguish generated and measured detail.
Changing geometry will invalidate derived visibility. Extra page memory
and generation time must fit existing budgets. A height field still needs
a separate solution where undercuts are visible.

## How we would know we were wrong

Reject if a matched coarse render fails to reduce direct-light error
against supersampled geometry at held-out angles, if shadows double,
if transitions become visible, or if the Dive budget fails.
