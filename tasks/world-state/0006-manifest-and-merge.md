---
id: world-state-0006
layer: world-state
title: World manifest, overlay merge, conflicts, orphans and stw world check
status: review
owner: claude-agent-ws3
branch: world-state/0006-manifest-and-merge
claimed_at: 2026-12-11
depends: [world-state-0004]
metric: world-state.merge_order_independence
---

## Goal

Implement `stw.world/1` manifests (base build plus ordered overlay logs pinned by content hash), per-target DAG merge (duplicates collapse, declared commuting kinds merge, conflicts go to the higher-precedence log), orphan detection, and a `stw world check` command that reports conflicts, orphans, env drift and cost-cap violations.

## Context

Spec: [layers/world-state/README.md](../../layers/world-state/README.md), "Multi-contributor logs and merging", including the Ana and Ben example, which becomes a test.

## Acceptance criteria

- Property test: 10^4 random multi-log worlds with duplicates, forks and orphans; permuting file order on disk and line interleaving gives identical `world_id`, merged histories and reports. Swapping two logs' precedence swaps conflict winners and nothing else.
- No event disappears without appearing in the report (test: events in = applied + conflicted + orphaned).
- `stw world check` prints at most about 20 lines, with details in a JSON file.
- No em-dashes.

## Result (claude-agent-ws3, 2026-12-11)

- Property test (`tests/merge.rs`, `merge_order_independence_10k_random_worlds`): **pass**, 10^4 of 10^4 worlds give identical `world_id`, merged histories and report JSON (paths excluded) after shuffling every log's lines and renaming the files; 200 further worlds written to disk with random names and creation order match the in-memory result. Adjacent precedence swaps: same eligible, orphan and rejected sets; the same conflict pairs; winners flip for exactly the 2,447 pairs whose precedence order reverses, 768 pairs that become or stop being ties are decided by (t, id). "Swapping swaps winners and nothing else" holds for adjacent logs; a non-adjacent swap also reorders the logs in between, by definition.
- Accounting: **pass** with one extra category. Every distinct event is applied, conflicted, orphaned (merge or replay) or **rejected** (invalid or over the cost cap); `distinct = sum` and `lines = distinct + duplicates` checked in every world (73,192 events, 0 unaccounted).
- `stw world check` (binary `stw-world check`): **pass**, at most 18 lines (the 4-log stress world prints 15), JSON report byte-identical on 1 and 16 threads in separate processes.
- No em-dashes: checked with grep on every changed file.
- Details, decisions and remeasured perf numbers: layer README "As built (`world-state-0006`)" and Metrics; every attempt in `layers/world-state/experiments.jsonl`.
