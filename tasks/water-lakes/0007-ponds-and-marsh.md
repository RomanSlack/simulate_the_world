---
id: water-lakes-0007
layer: water-lakes
title: "Natural ponds and marsh open water for the Jordan River corridor and the lake fringe"
status: open
owner:
branch:
claimed_at:
depends: [water-lakes-0003, data-pipeline-0007]
metric: lakes.marsh_open_water_err
---

## Goal

Place the small water of the natural valley: oxbows and marsh along a meandering Jordan River, spring-fed ponds (Warm Springs area), fringe wetlands around the Great Salt Lake. Inputs: USFWS National Wetlands Inventory polygons with the human modifiers `h` (diked/impounded) and `x` (excavated) removed, 3DHP/NHDPlus HR waterbodies with reservoir codes removed, depressions and wetness of the un-humaned terrain; procedural ponds below data resolution seeded by `procgen-core`.

## Acceptance criteria

- New metric `lakes.marsh_open_water_err`: open-water fraction per 1 km cell in NWI natural palustrine and lacustrine polygons vs the generated water coverage over the same cells: mean absolute error <= 0.1 (provisional); added to the spec's Metrics.
- No pond in cells the un-humaning mask marks as excavated or impounded; listed differences with NWI explained.
- Body table rows for ponds (`Pond`, `Marsh`) with fresh-water IOP sets; handshake documented with `ecology` (emergent vegetation density shelters wind and hides open water).
- Touches `pipeline/` for the inputs: coordinate with its owner. No em-dashes.
