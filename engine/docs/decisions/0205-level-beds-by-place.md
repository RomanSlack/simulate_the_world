# ADR 0205: Level beds on alpine rock, switched on by place

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** ecology (alpine ground, ADR 0107), apps/stw (alpine frame)
**State:** written, but not compiled, tested or rendered as of 2026-12-25 01:20 (no build slot). Do not accept before the `basin` pose and a home view were compared with `STW_BEDS=0`.

## Context

The alpine ground (ADR 0107) knows one rock: the pink, ice-polished quartzite of Lake Blanche, cut by one set of joints that dip 86, 82 and 17 degrees. It is drawn on every surface above about 2,800 m. A transfer test on Mount Timpanogos (`bench/places/timpanogos.sh`, pose solved from a photo) showed a pink plaid dome where the real wall has dozens of nearly level grey and tan ledges. A second test at Mirror Lake in the Uintas found the same gap.

Mapped geology at the summit and in the basin (Macrostrat units at 40.391 N, 111.646 W and 40.401 N, 111.645 W): Oquirrh Formation, Bear Canyon Member, "gray to tan, limy to quartzitic sandstone with interbedded gray to black, thin- to thick-bedded, cherty to locally sandy limestone".

## Decision

- `shaders/alpine_beds.slang` draws beds of about 52, 13, 3.2 and 0.8 m over one plane of the planet, so a ledge follows the contour round a cirque. Boundaries, colour and hardness come from integer hashes of the bed number. Hard beds stand as risers, soft ones lie back as benches that carry scree, or turf where the 30 m cover is green. Flutes and stains run down the wall. Each size fades before it goes under the footprint.
- These rocks break and do not polish: where the slope is under about 35 degrees, slab becomes rubble. `Field::mix` holds the same rule, so plants root where the picture shows soil.
- Place decides: a circle (`alpine::BEDS`, centre, radius) with a fade over its last 8 %. Outside it nothing changes; a test holds Olympus, Blanche, Cecret, Mirror Lake and the home view at a share of 0.

Estimates, not measurements: the four thicknesses, the dip (1.5 degrees, from beds that look level within 2 degrees on photos toward the south and the west), and the bluer grey.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Lithology from the rock field (`geology/rock`) | It ends at 40.394 N, 300 m short of the summit, and calls this rock quartzite-sandstone like Olympus. The formation map (ADR 0253) should replace the circle once it covers the place. |
| Ledges as real geometry from the height data | Better, and needed for the outline. The best public heights found here have 10 m cells, which hold the 52 and 13 m steps only. |

## Consequences

More places need more rows (the Uintas next), each with its own colours. The outline stays as smooth as the height data.

## How we would know we were wrong

A blind comparison at the `basin` pose prefers the old rock, or a published dip for these beds is above 5 degrees.
