# ADR 0047. Interception shared across explicit vegetation

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** apps/stw, trees-broadleaf, trees-conifer stand, grass and shrubs

## Context

ADR 0038 separates ground burial and intercepted snow. Trees can unload
even when deep snow remains underfoot. An exposed branch sheds sooner
than a sheltered one. The conifer stand already tracks interception,
but the mesh trees only tinted the upper surfaces of bare branches.

## Decision

Use a single frame input for explicit vegetation. Components are available
fresh interception (0 to 1), eastward and northward wind (m/s), and a
thaw driver (0 to 1). Use the existing snow field and interception age for
the default near the camera. Without weather history, wind and thaw
drivers default to zero. Keep ADR 0038's spatial field on the far stand.
Ground depth and plant identity do not depend on the experimental drivers.

Trees and shrubs retain load according to exposure. Grass can use the
same drivers on protruding blades while keeping ground burial and the
emergent field. A temporary override on the stand is for controlled
comparisons with the explicit foliage.

With --snow, STW_PLANT_SNOW=load,east,north,thaw prescribes a state.
STW_PLANT_SNOW=cycle drives a 16 world-second evaluation loop. Use
2013-02-01T17:40 UTC to start at zero, reach full loading at second 5,
peak wind at 9 and thaw from 9 through 15. Neither override represents
the weather on that date.

## Alternatives and limits

Simply applying the ground albedo to an entire crown misses the gaps
under loaded branch tiers. Physical snow mass, latent heat and sliding
would require storm SWE and branch temperatures plus a wind history.
Until those exist, the coefficients are appearance hypotheses. Test
dry replay, the near-to-stand transition, shadow stability, and pacing.

[Spruce interception observations](https://harvest.usask.ca/items/bd7a1efa-12ad-4f8f-a7ed-839f8fd068c2)
and [weighing-tree observations](https://doi.org/10.1002/hyp.14922)
motivate load, warmth, sunlight and wind as drivers. Neither calibrates
the parameters for Utah.
