---
id: procgen-core-0010
layer: procgen-core
title: Move the layer id table into procgen-core (ADR 0015)
status: claimed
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
