# ADR 0044. Lake water in the grass root mask

**Status** Proposed
**Date** 2026-12-12
**Affects** water-lakes, grass, apps/stw

## Context

Grass clumps appear through open water at Lake Blanche. The river mask
already avoids placing roots in wet grid cells. The lake body raster includes
dry land near the shoreline.

## Decision

Share the active immutable lake region by Arc. At anchor build, OR the river
mask with the test of actual ground elevation against the local lake level
for that body and month. Reuse the grass wet mask. No new per-frame pass.

## Alternatives considered

Discarding blades after rendering would still write depth over open water.
Excluding every root in a body texel would clear dry banks.

## Consequences

Adds CPU work per anchor and a grass dependency on water-lakes. Replacing
the region requires refreshing the anchor. Month swaps must not retain the
old region.

## How we would know we were wrong

Check dry bank retention at eye height, open-water vegetation, month changes
and anchor worker latency before acceptance.
