# ADR 0147: One litter system, driven by the plants that stand there

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** ground-litter (new crate), app surface resolve, trees-broadleaf (one read accessor). Would replace the forest floor of ADR 0052.

## Context

Ground under trees is bare terrain, or, with `STW_FOREST_FLOOR=1`, one brown for every species with green moss over much of it. Neither knows which tree stands there. Measured Utah forest floor is different: litter and duff cover 64 to 86% of the ground in closed stands, moss about 1%, and a hectare of Wasatch spruce-fir carries 924 down logs, 134 standing dead trees and 3,044 seedlings (US forest inventory; method and table in the layer README).

## Decision

1. **Plants in, litter out.** The layer takes a list of plants (address, crown radius, stem radius, species) and nothing else about vegetation. Every species has one row in `shed.rs`: leaf shape and size, measured fresh and old colour, cones, bark, forest type.
2. **An integer field.** Litter cover per 1.1 m cell is an integer sum over the plants (plateau under the crown, exponential tail), 573 m across. It is the same in any plant order and any window, so yes or no decisions may be taken from it.
3. **Objects with a parent.** Logs, stumps and branches belong to `deadwood` (ADR 0142) when it is on, and are laid here only without it. Logs in five decay classes, stumps, branches, cones, seedlings, mushrooms and burrow mounds are one hash per slot of a planet-fixed cell. Each takes species and rates from a plant within 23 m. Rates are the inventory's, scaled by how closed the stand is (litter cover over the 72% the crews found on average, at most 1.39).
4. **A floor whose mean is known.** `litter_floor.slang` lays needles, leaves by species and twigs in random layers and carries the expectation of every layer next to its value. The result is scaled to the measured mean, so near and far agree.
5. **Contracts.** Objects write `app.surface_ldr`, `grass.surface` and `vis.depth` as ADR 0101. The field texture and its uniform are bound to the resolve (bindings 45, 46). Any other ground pass may include `litter_field.slang`.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Extend `duff.slang` | One species, one brown, no known mean; its logs live in grass buckets and hold a fraction of the measured wood |
| A baked litter texture per species | An authored image, and it repeats |
| Real leaf geometry on the ground | About 1,000 leaves per m2. Worth it inside 2 m later, for relief at a grazing view |
| Litter from the ecology field instead of the trees | Cheaper far away, but litter would not lie under the tree that dropped it. The right source beyond 286 m |

## Consequences

One place to change what lies under a tree. A new species needs one row. Shrubs do not feed it yet: they are placed on the GPU, so sagebrush and near oak have no litter until their lane publishes a plant list. Beyond 286 m the floor fades to the terrain's own colour.

## How we would know we were wrong

- `tests/inventory.rs`: wood, branches or seedlings per hectare leave the inventory's range, or an object depends on the anchor or the order of plants.
- `tests/floor_gpu.rs`: mean colour or cover moves with distance by more than the stated limit.
- A blind judge prefers the terrain without it under trees at eye height.
