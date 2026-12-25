# ADR 0091: Far crowns are traced volumes

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** trees-conifer (stand pass)

## Context

Past the tree map (ADR 0090, about 5 km) and for every broadleaf crown, the stand drew each crown as an ellipse on the terrain plane with a sphere's shading. From the valley a forest read as round dots of one size on smooth ground, and past about 8 km it was smooth paint.

## Decision

- A crown is a volume standing on the local terrain plane: a cone from its live base to its top for conifers, the form's spheroid for broadleaf crowns, on the same planet-fixed 4 m lattice. Heights and widths vary together from 0.45 to 1.25 of the form.
- Each pixel walks its view ray through the lattice from the eye down, then a sun ray from one extinction length inside the crown it met (or from the ground). Light falls off with the path through foliage at 0.8 per metre, so lit tips, dark undersides, black gaps and shadows on the ground come from one rule.
- A ray stands for a pixel: a crown and its shadow grow by half a pixel and count by the share of the pixel they cover. Without that, crowns under a pixel flicker in motion (measured in `experiments.jsonl`).
- Crowns are drawn while their radius is over 0.35 to 0.9 pixels (was 0.7 to 2.0): trees are several times taller than that.
- On rock, trees gather in hollows at 30 m and in cracks at 7 m, around the same lidar cover. They were spread evenly. Everywhere, forest gathers in 120 m draws, in clumps of occupancy c^0.8.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Baked view-dependent impostors | Needs an atlas per form, sun and view; the traced cone has the right outline and light at 2 to 20 pixels for less memory. Later for crowns over 30 pixels |
| Extending the tree map to 25 km | Better, since placement would match exactly. 25 times the cells at the present size; needs a coarser ring |

## Consequences

The stand pass costs about 3 times the disc pass in the worst view (telephoto, forest over the whole frame), measured on a shared L40S, so indicative only. The drawn crowns no longer follow the statistical disc area exactly; their mean light is calibrated to it with one gain.

## How we would know we were wrong

Shimmer in motion at the 0.35 pixel limit, a visible seam at the edge of the tree map, or the stand over its share of the frame on the reference machine.
