---
id: procgen-core-0010
layer: procgen-core
title: Move the layer id table into procgen-core (ADR 0015)
status: review
owner: claude-agent-ids
branch: procgen-core/0010-layer-id-table
claimed_at: 2026-12-11
depends: [world-state-0006]
metric: none (contract)
---

## Goal

ADR 0015 (accepted) makes `procgen-core` the owner of a frozen, append-only layer-name to u16 table, starting from the provisional table in `layers/world-state/src/layers.rs`. Move it, re-export it from world-state for compatibility, and replace the ad hoc ids found by ADR 0012 (terrain 3, clouds 19, lighting-gi 0x4C47, S14 40/41) with table entries.

## Acceptance

- One table, in procgen-core, with a test that fails if any existing entry changes value.
- Every crate that seeds from a layer id uses the table; grep finds no literal layer ids.
- Two Trees hashes unchanged (growth@1 keys leave the layer id out).

## Result (claude-agent-ids, 2026-12-11)

- Table in `layers/procgen-core/src/layers.rs` (explicit name, id pairs; `const fn layer_id`, `layer_name`), test `pinned_ids_never_change` pins all 29 pairs and the append-only prefix; uniqueness test. Re-exported as `stw_world_state::layers`; world-state's copy deleted.
- `clouds` reads `CLOUDS_LAYER_ID` from the table (19, unchanged).
- Lead decision (same day): `terrain` 3 to 9 and `lighting-gi` 0x4C47 to 21, done. `terrain/lidar_rmse_m` unchanged (valley 0.0586 m, mountains 0.1066 m; level 23 has no octaves), `terrain/normal_err_deg` 0.003326 to 0.003350 deg, lighting-gi tests pass. ADR 0012 point 5 noted as superseded on ids; ADR 0015 context fixed. Acceptance point 2 met: no literal layer ids outside procgen-core's golden test vectors.
- No stored hash or golden changed: see the procgen-core README log for the tests run.
