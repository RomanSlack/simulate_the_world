# ADR 0351: What a place knows, and how landforms share it

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** terrain (landforms), geology (reads its rock field), data (one new derived file)

## Context

Every landform generator (ADR 0350) decides from the fields of `Site` where it belongs. Nobody filled them, so thresholds
were guesses. Generated relief acts outside the lidar, on about 100,000 km2 where the rock field has no data either.

## Decision

1. `landforms/fields.rs` fills `Site` from the level-19 height pages: slope, curvature and twist by a 3 x 3 fit with about
   35 m support; contributing area and height above the channel by priority flood and multiple flow; steep ground above
   within 500 m on the same side of the valley. All are interpolated between cells without steps.
2. Drainage is routed in planet-fixed tiles of 512 cells with a margin of 512, blended over 64 cells. Values depend on the
   address and the pages only, never on the window asked for.
3. The kind of ground comes from the USGS state geologic map (SGMC, 1:500,000) with its unconsolidated units kept apart,
   rasterised once to level 18: `$STW_DATA/derived/geology/ground/v1/utah.ground`, 9.6 MB, by `layers/terrain/tools/ground_map.py`.
   Bedrock answers only where a tenth of the cell or more is bare; else the slope is mantled.
4. `landforms/shares.rs` divides a place among the landforms: the specific one first, the next gets what is left, in two
   sheets that add up (what the ground is made into, what is cut into it). No division by the sum.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Window around the camera, as `drainage.rs` of the slope cover | The same place gets other values from another window; generated pages need one answer |
| Divide by the sum of weights | Median sum is 3 to 4 in the mountains, so each landform keeps a quarter to a third of its height |
| Ground from height and slope alone | Called a floodplain lake bed and two moraines colluvium |
| Finer map (UGS 1:24,000) | Better borders, but not one product for all of Utah; later |

## Consequences

A tile costs about 1.3 s of one core and 24 MB, once. Areas beyond 9 km of catchment length are lower bounds. The order in
`shares.rs` is a judgement and must be extended for each new landform; one that is not in it is added on top in full.
Utah only.

Still to add, specified in `docs/research/landforms/fields.md` and prototyped in `landforms/lines.rs`: the nearest channel line and the fall
at a chosen width. Both change `Site`, so they come after the first landforms are wired.

## How we would know we were wrong

The table of 30 known places in `docs/research/landforms/fields.md` changes kind; more than 2 % of a window has no landform
or any place has five; a line shows in generated ground along a tile edge or a border of the map.
