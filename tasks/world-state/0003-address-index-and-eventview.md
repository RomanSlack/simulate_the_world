---
id: world-state-0003
layer: world-state
title: Morton address index, subtree_has_events and EventView
status: review
owner: claude-agent-ws2
branch: world-state/0002-0005-chain
claimed_at: 2026-12-10
depends: [world-state-0002]
metric: world-state.index_query_ns_p99
---

## Goal

Implement the address index (targets sorted by `face << 64 | morton(I, J)` of their finest-unit anchor; region cells in a hash set), `World::subtree_has_events(CellKey) -> NodeFlags` and `World::view(key, t) -> EventView` (own and inherited events; `state` and `summaries` stubbed until 0004).

## Context

Spec: [layers/world-state/README.md](../../layers/world-state/README.md), "How events reach generators" and "Address index". Called once per newly allocated node (S1b: about 750 per frame at 2 px), inside a main-thread budget of 0.1 ms per frame.

## Acceptance criteria

- Correctness against a brute-force scan on 10^5 random events and 10^6 random query keys at levels 0 to 32, including face edges and corners: 0 mismatches.
- Region events found from any descendant key (ancestor walk); object events found from every ancestor cell.
- `world-state.index_query_ns_p99` <= 200 ns at 10^6 events (CPU microbench, load average recorded).
- An empty index returns all-zero flags with no allocation.
- No em-dashes.
