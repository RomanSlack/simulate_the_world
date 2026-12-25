# ADR 0142: Dead wood is a layer of fallen trees, calibrated to forest inventory

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `deadwood` (new), `trees-conifer`, `trees-broadleaf`, `ground-litter`, app

## Context

Wasatch forests are full of dead wood: 924 logs, 2.7 km long together, 89 m3, on a hectare of spruce-fir, 852 logs in aspen, 684 in Douglas-fir (US Forest Inventory and Analysis, Utah, Wasatch counties; reduction by the `scout-understory` lane). The engine drew none. Dead conifers stood in the conifers' map as thin open shapes, dead aspens not at all.

## Decision

1. New crate `layers/deadwood` owns dead wood: snags, logs, stumps, root plates and their pits, and branches over 25 mm. Needles, cones and twigs under 25 mm stay with the forest floor.
2. The unit of placement is a **fallen tree**, not a log: butt, fall direction, decay class 1 to 5 and the way it came down (thrown, snapped, rotted off). Pieces, plate, pit and stump follow from it, so they lie in line.
3. What exists comes from integer hashing over planet-fixed cells, thinned by the crown cover of the living trees around. The butt takes the most open of three spots; the trunk may not cross a living stem.
4. Trees per hectare and diameters are not in the inventory (it counts pieces). They are set so the generated pieces give back its pieces, metres and cubic metres within 15% (`tests/inventory.rs`). Decay classes are the measured shares.
5. Dead conifers keep the place, height and break the conifers' own map gives them, so far spires and near snags agree. `deadwood` only draws them near. Dead broadleaves are placed here.
6. It writes the trees' shared targets (surface, depth, both sun maps of ADR 0135), so shadows and the resolve need no new code. Off with `STW_DEADWOOD=0`.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Logs placed one by one (`ground-litter` ADR 0131) | matches the count, but pieces do not lie in line and have no stump or root plate |
| Every fallen tree tied to one dead stem of the living map | later: needs stand history (`scout-succession`) |

## Assumptions to test

Shares thrown, snapped and rotted off; root plate size (3 to 4 butt diameters); mean piece length by decay class; the colour of sun-bleached wood (between a measured weathered board and a photograph).

## Consequences

- `trees-conifer` gains `draw_snags` and `Shoots::snag`, `trees-broadleaf` gains `near_plants`.
- Dead wood ends at 320 m. Beyond that only the conifers' far spires remain; the ground tone does not yet know about logs.
- Not yet: driftwood, juniper skeletons (no juniper stand data yet), limber pine's own load.

## How we would know we were wrong

The inventory test drifts past 15%; blind comparisons prefer the forest without it; the two passes cost more than their slice.

## Sources

- USFS FIA DataMart, Utah: COND_DWM_CALC, DWM_COARSE_WOODY_DEBRIS, TREE (read 2026-12-24).
- Alexander, R. R. 1987. Ecology, silviculture, and management of the Engelmann spruce-subalpine fir type. USDA Agriculture Handbook 659.
