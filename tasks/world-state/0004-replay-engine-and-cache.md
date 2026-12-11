---
id: world-state-0004
layer: world-state
title: Sim trait, world-time replay, state ids, prefix checkpoints and disk cache
status: review
owner: claude-agent-ws2
branch: world-state/0002-0005-chain
claimed_at: 2026-12-10
depends: [world-state-0002]
metric: world-state.replay_determinism_pass (toy sim) and cached load time
---

## Goal

Implement the `Sim` trait and registry, replay in world time (processes over intervals, instantaneous events, (t, topological rank, id) order, orphans), `state_id` and `state_hash`, prefix checkpoints, the content-addressed disk cache under `$STW_DATA/cache/world-state/`, and the worker pool with priority tiers P0 to P2.

## Context

Spec: [layers/world-state/README.md](../../layers/world-state/README.md), "Event model" sections 4 to 7 and 9, "Determinism rules", "Budgets". Use a toy deterministic simulation in tests (for example an integer random walk with a `break` event) so this task does not wait for `trees-conifer`.

## Acceptance criteria

- Toy log replayed on 1 and 16 workers, in two processes: identical `state_hash`es.
- Inserting an event earlier in world time replays only from the nearest checkpoint (counted in a test).
- Orphaned events are skipped and reported, never panic.
- Measured: cached load of a 1.25 MB state (read plus zstd decode) on the reference machine, p50 and p99, load average recorded. The spec assumes about 2 ms; update the replay budget in the README with the measured number.
- The worker pool never runs on the render thread; worker count configurable (default 2 while flying).
- No em-dashes.
