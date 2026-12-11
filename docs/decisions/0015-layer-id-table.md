# ADR 0015: Layer ids are a frozen, append-only table owned by `procgen-core`

**Status:** Accepted (2026-12-11, claude-lead under standing delegation; consistent with ADR 0012). Follow-up task procgen-core-0010 moves the table.
**Date:** 2026-12-11
**Affects:** `procgen-core` (owner), `world-state`, every layer that places objects or seeds noise (`ecology`, `trees-conifer`, `terrain`, ...)

## Context

`ObjectKey { cell, layer: u16, index }` (ADR 0006 point 6) and every seed (`seed4(key, layer_id, stream)`, `LayerSeed::placement(world, layer, placement_version)`, procgen-core README "Seeds") take a **u16 layer id**. The id is an input to every hash, so it decides what the world looks like: renumbering a layer re-rolls all of its noise and moves all of its objects, exactly like a `placement_version` bump, which procgen-core calls a breaking change that needs an event-log migration.

Today there is no table. `stw-world-state` ships a provisional one (`layers/world-state/src/layers.rs`, LAYERS.md row order from 1, `ecology` = 24, `trees-conifer` = 27), procgen-core's tests use a golden constant (`GOLDEN_LAYER = 7`), and three layers had already picked ad hoc ids that disagree with or bypass the provisional table: `terrain` 3 (the table's `streaming`), `clouds` 19 (matches) and `lighting-gi` 0x4C47 (ADR 0012 point 5), besides `trees-conifer`'s `two-trees` tool using the provisional table. None of these ids is in a stored golden, so this is still the cheapest moment to fix the rule: `procgen-core-0010` moved terrain to 9 and lighting-gi to 21, re-rolling only their procedural noise and sample sequences.

What already insulates saved worlds: event files name layers by **string** (`"layer": "ecology"`), so event ids, logs, world ids and `state_hash`es do not depend on the numbers; growth@1's tree key leaves the layer id out. Only in-memory keys, `state_id` (a cache key) and procedural content do.

## Decision

1. **`procgen-core` owns the layer id table** (`stw_procgen_core::layer_id(name) -> Option<u16>`, `layer_name(id)`), because it owns `ObjectKey` and the seeds that consume the id. `stw-world-state` re-exports it and deletes its provisional copy.
2. **Ids are frozen and append-only.** An id, once merged to `main`, is never changed or reused; a removed layer leaves a hole. New layers take the next free id. 0 means "no layer". Ids are not LAYERS.md row positions (rows move when layers are added in the middle of a section).
3. **Initial assignment = the provisional table as it is** (LAYERS.md order at 2026-12-10, `core-coords` = 1 ... `flowers` = 29), so the Two Trees world, its bookmarks and procgen-core's golden layer 7 (`world-state`) stay valid. A test in procgen-core pins all 29 pairs.
4. **Files never contain layer ids**, only names (already true for `stw.event/1`, `stw.bookmark/1`). A binary format later (spec open question 2) maps names through this table at the edge.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Id = hash of the layer name, truncated to u16 | Renaming a layer re-rolls it; 29 names in 2^16 already have a 0.6% collision chance, rising with every layer and sub-class |
| Id = LAYERS.md row position, computed | Inserting a row renumbers every layer below it, which is a world-wide content change |
| Keep the table in `world-state` | `procgen-core` cannot depend on `world-state`, and seeds are where the number matters most |
| Wider ids (u32) | No need: 2^16 layers and classes is plenty; changing the key layout is ADR 0006 territory |

## Consequences

- One small procgen-core task: move `layers.rs` (60 lines plus the pinned test) into `stw-procgen-core`, re-export from `stw-world-state`. No output changes.
- Adding a layer that places objects or seeds noise is one appended line in procgen-core, reviewed like any contract change.
- Sub-classes that need their own seed domain (for example tree species) use the `stream` word, not new layer ids.

## How we would know we were wrong

Two layers need the same seed domain (a split or merge of layers) and a frozen id forces a migration anyway; or the table grows past a few hundred entries because ids are being used for classes, which would mean classes need their own key word.
