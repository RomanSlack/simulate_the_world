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
  - Cost, RTX PRO 4500, shared with other jobs, 1600 x 1000, so an indication only: group `shore` p50 0.25 ms (max 0.71) in round 4, 0.49 ms in the last build while two of its own renders ran at once (max 9.2, contention). Not measured: a view without a lake, the CPU time of a build, the reference machine.
  - Verdicts (blind, `STW_SHORE=0` against on). Round 3 (0ea0a17e3): near shore won 2 of 2, far shore lost. Last build (82cf8bf8e): bank won, line won narrowly, along tie, far shore lost. **Not ready to merge.**
  - Next, in this order. Causes 1 and 2 are from reading the shader, not tested:
    1. Dark stripe along the far shore: `damp` widens with `foot` and `dark` still blackens the terrain where `cover` has faded. Fade both out with `foot`.
    2. White teeth at the foot of blocks: the film also runs on terrain-drawn blocks. Multiply `film` by `1 - raised`.
    3. Give `shore_stones` back its filter (`shore_field.is_none()`), or keep only blocks under about 0.5 m: since terrain T6 the rim stacks into heaps higher than the eye.
    4. Rock: tan to rust-red quartzite, bedrock slabs running into the water (`Sources::rock` is still `None`), cobbles only in pockets between.
  - Never run: a pose with snow, a creek pose, a live flight (the no-wait path), and the tests of `grass`, `water-lakes`, `terrain-micro` and `trees-broadleaf` after the changes here. The five tests and clippy of this crate passed at b4a61d5b1's Rust code; the later commit touched only its shader and `engine.rs`.
  - Only on pods: raw frames `/root/we-raw/` and JPGs `/root/we-out/` (pod 4 rounds a3, b3, a4; pod 8 a9, b9). Again with `STW_REMOTE_WT=/root/wt tools/remote bench/shore_set.sh out/new "line across along bank"` after `cargo build --release -p stw-app`, with `STW_SHORE=0` in front of the script for the old picture.
