# ADR 0084. Test weathering against the regenerated Olympus surface

**Status:** Proposed
**Date:** 2026-12-19
**Affects:** terrain and geology

## Context

The [study](../research/olympus-joints.md) creates metre-scale fractures in
geometry. The original quartzite material adds a second set of dark lines
at unrelated positions. Even with those disabled, the close view has little
structure in shadow. Terrain publishes the actual shading normal (0028)
and geology already evaluates quartzite in a planet-fixed lattice (0025).

## Decision

Test an opt-in response in geology's existing rock material pass. Keep the
regenerated shape for the main steps. Use a shared 3D field for smaller
mineral colour changes and relief, projected onto the current tangent
plane and filtered by footprint. Preserve the measured exposure map, rock
end member and pass interface. Defer any promotion into the shared
materials library until the image and budget tests justify it.

## Alternatives considered

| Option | Limitation |
|---|---|
| Darken the existing cracks | The unrelated crack pattern remains visible |
| Increase the geometry resolution alone | The finest page still cannot show grain or small patches of crust |

## Consequences

The experimental response adds shader work. Compare the same camera with
and without it, verify the mean under changing footprints, and measure on
the reference GPU before adopting. Its mineral variation is synthetic.
No new layer contract, asset or default change.

## How we would know we were wrong

Reject a visible change of brightness on approach, sliding features,
excess contrast compared with reference rock, or a failed frame budget.
