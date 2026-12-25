# ADR 0186: One signed field for the water's edge

**Status:** Proposed
**Date:** 2026-12-25
**Layers:** shore (new), water-lakes, grass, terrain-micro, trees-broadleaf, `apps/stw`

## Context

Each layer decided for itself where the water stands. The lake pass cut water at the drawn depth, grass and trees asked a 93 m raster, loose blocks asked a 2.4 m one. The results disagreed in the picture: trees stood in Lake Blanche, lawn ran into the water, and the bank had neither a wet band, a washed strip nor stones.

## Decision

1. `stw-shore` owns one field on the planet's cube lattice (level 24, about 0.6 m, and level 22 for the far window). A node holds the water level, the drawn ground, the signed distance to the water line, the height up to which the bank stays bare, stoniness and the height of the drift line.
2. A page is a pure function of its address. The water line is where the drawn terrain crosses the drawn level between two nodes. Pages carry an apron wider than the distance they store, so a page never depends on its neighbours.
3. In the picture the height above the water is the drawn depth minus the drawn level, per pixel. The wet band therefore begins at the water line exactly. The lake pass leaves its own damp band out when this layer runs.
4. Stones, dead stems and sedge are geometry in `vis.depth`, drawn before the water, so the lake pass cuts them at the water line.
5. Other layers ask the field: `Node::bare()` (nothing roots there) and `drowned()` (no trunk below the water).

## Consequences

- Creeks are in the field's interface but not connected yet: their beds are not cut into the terrain, so height above the water means something else there.
- Valley lakes keep the `wetland` layer's marsh and salt margin; the field starts at 2,000 m.
- Cost and verdicts: see the layer README and `experiments.jsonl`.

## Known and not known (2026-12-25)

- Known: the field is continuous over page borders, zero lies on the drawn water line within 2 cm, and no trunk it is asked about stands below the water (CPU tests). Seen from the bank it was preferred blind; seen across the lake it was not, because of a dark stripe.
- Not known: cost on the reference machine, behaviour in live flight, winter pictures, and how it meets inlet creeks. It should not be accepted before the far shore is repaired and judged again.
