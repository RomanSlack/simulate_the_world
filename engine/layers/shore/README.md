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

- 2026-12-25 (water-edge-b2): first version. Stones sit in the water and are cut at its line, the bank is washed bare up to the height the field gives, no trunk stands below the water. What it took:
  - Light. The clear-sky irradiance made everything blue under cloud; the layer now uses the exposed sun and sky weights of the surface resolve.
  - Order. The lake copies the dry scene as its bed. The graph ran that copy before `shore.ground`, so the copy now reads the sky view and runs after it. Under water the layer hands over clean dry stone: film, silt, weed and the loss of light in water are the lake's, and doing them twice made the bed black.
  - Drowned ground is NaN for trees. The willow search compared against it and lost the whole belt; no ground now counts as water there.
  - Flight. Live, a new field is taken when it is ready and never waited for. Films and stills wait for each one. Only a window that moved is uploaded. Under snow the layer is off.
  - Cost, RTX PRO 4500, shared with other jobs, 1600 x 1000, so an indication only: group `shore` p50 0.25 ms, max 0.71 ms over four lake views. Not measured: a view without a lake, the CPU time of a build, the reference machine.
