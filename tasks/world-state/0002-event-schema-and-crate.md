---
id: world-state-0002
layer: world-state
title: Crate stw-world-state with the stw.event/1 schema, canonical JSON and BLAKE3 ids
status: review
owner: claude-agent-ws2
branch: world-state/0002-0005-chain
claimed_at: 2026-12-10
depends: [world-state-0001]
metric: world-state.event_bytes and event round-trip identity
---

## Goal

Create `layers/world-state` as crate `stw-world-state` with `Event`, `Target` (cell, region, object, objects, part over `stw-procgen-core` keys), a `SimTime` stand-in, RFC 8785 canonical JSON, `compute_id` (BLAKE3-256), JSONL log reading and writing (`stw.log/1` header), and the integer-only rules (no floats; u64 and i64 as decimal strings).

## Context

Spec: [layers/world-state/README.md](../../layers/world-state/README.md), "Event model" sections 1 and 2 and the three worked examples. Add `blake3` and a JSON crate through `[workspace.dependencies]`.

## Acceptance criteria

- The three worked examples parse, re-serialize byte-identically in canonical form, and have stable ids (golden test).
- A float anywhere in an event is rejected with a clear error; a u64 written as a JSON number above 2^53 is rejected.
- Property test: 10^5 random events round-trip (parse(canonical(e)) == e, id unchanged).
- `world-state.event_bytes` reported for the examples (target: hermetic grow <= 1 KB canonical).
- `cargo clippy --all-targets -- -D warnings` clean. No em-dashes.
