# ADR 0185. Plant shadows walked crown by crown

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** shrubs

## Context

From the end of the plant sun maps (ADR 0135: oak 110 to 160 m) shrubs were lit in
`shrubs.surface` by a search for the first crown on the sun's ray. It looked at four stations,
made every ground shadow equally dark, and shaded a crown by the distance to that first crown.
Where crowns fall under a pixel the far statistics took over, and nothing tied the two levels
together.

## Decision

A point asks which crowns stand between it and the sun, and takes light through each of them.

- **Who stands there** comes from `crown_of`, the one function that decides where a lattice
  crown grows and how large it is. The view ray uses the same function.
- **The walk** (`sun_left`) follows the sun's ground track in slabs of 2 m cells, four wide and
  four deep, at most 12 slabs. Each cell is met once.
- **The light left** is Beer's law over the path inside each spheroid (optical depth 3 down a
  crown's axis), the crown's own path included. The edge is as wide as the sun's disc and the
  pixel make it.
- **Far**, `veg_view` gives the shaded share as before, times a fit to the drawn crowns, because
  it knows only equal, opaque crowns.

Switched on, it replaces the old sun search in `shrubs.surface`. The sun maps, the broadleaf rings and the
conifers' trace are untouched, and none of them draws these crowns' shadows, so nothing is
counted twice. It is off by default: `STW_PLANT_SUN=1` is the walk under the old leaf shading, `2`
adds darker shade, leaf-coloured where neighbours hide the sky, with the far mean fitted to it.

## Not covered

- Shrubs drawn as leaves (45 to 160 m) still take no shadow from one another past the sun map.
- Conifers, broadleaves, sagebrush and grass tussocks keep their present shadows.
- Nine percent rms between drawn crowns and far statistics misses the 3 percent aimed for.
- The far terms use the cover of the pixel, not the cover inside a thicket, so slopes with
  scattered thickets can still change brightness with distance.

## How we would know we were wrong

`tests/crown_walk.rs` runs the shader's own text on the CPU against every crown of the lattice
one by one. Reject if a blind review does not prefer it from 100 to 800 m, or if the pass costs
more than 1.5 times the old search.

## Result so far (2026-12-25)

Not ready to be switched on. Blind reviews against the old search: `1` won vv014 modestly (before
the merge of the swarm branch); `2` won the low flight and lost vv014 narrowly, because its shade
is too blue. Cost: see the shrubs README log. The reviewer names the size and spacing of the
clumps, not their shadows, as the largest gap left.
