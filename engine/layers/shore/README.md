# Layer: Shore (`shore`)

**Maturity:** M0 (exploring; on by default on this branch, `STW_SHORE=0` turns it off). Crate `stw-shore`.
**Bands:** B4, B5.
**Depends on:** `terrain` (drawn heights), `water-lakes` (levels), `atmosphere`, `lighting-gi` (`light.sun_vis`), `render-core`.
**Decision:** [ADR 0186](../../docs/decisions/0186-shore-field.md) (Proposed).

## Purpose

Where water meets land at mountain lakes. One signed field on the planet's lattice holds the height above the water, the distance to the water line, how high the bank stays bare, how stony it is and where the drift line lies. The wet band, gravel, silt, river-worn stones, dead stems, sedge, the bare strip in the grass and the rule against drowned trees all read it. It does not own the water surface, waves or foam (`water-lakes`, `water-rivers`), nor willows (`trees-broadleaf`), nor the valley marsh and salt flats (`wetland`).

## Outputs

- `ShoreField::page(key)`: 64 x 64 nodes, a pure function of (window, face, page i, page j).
- `ShoreField::at(face, i, j)`: the field at a finest-lattice point; `Node::bare()` says that nothing roots there.
- `ShoreField::drowned(lat, lon, h)`: no trunk may stand there.

## Log
