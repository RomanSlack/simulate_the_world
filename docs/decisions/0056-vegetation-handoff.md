# ADR 0056. Match projected vegetation cover across viewing distances

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** grass, trees-broadleaf, apps/stw

## Context

On the south shore approach, tree bases and the crown envelope use different
distance ranges. Individual grass tufts use ecology as a probability per
candidate while the canopy uses it as final opacity. At a grazing angle even
sparse tufts can obscure the soil.

## Decision

Use distance to the stand for the measured tree handoff. Use the same
ecology lookup and expected population for grass blades and residual cover.
Apply the fraction of occupied sites before computing the probability of a
ray hitting any tuft. Preserve the soil contribution in gaps. No new output,
asset, or budget.

## Alternatives considered

| Option | Cost |
|---|---|
| Extend blade range | Quadratic candidate growth and subpixel geometry |
| Tint terrain | Fails when the view changes angle |

## Consequences

More small stems may be visible. Measure GPU cost and check shallow views
for excess projected coverage, especially over mixed communities.

## How we would know we were wrong

Reject if the moving grass front persists, silhouettes flash, or the frame
budget regresses. Check both shore.path.toml and ripple-descent.path.toml.

### Review notes

A foreground branch can share a derivative quad with the ground behind
it. Use the stored terrain normal when evaluating ground light ratios
through foliage. At a stone, the blade coverage must blend continuously
instead of triggering terrain shading on the whole stone. Grove-21 also
tried moving this correction after every material. That overlit the meadow,
so keep it specific to the explicit stone branch in apps/stw.
