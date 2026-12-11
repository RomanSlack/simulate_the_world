---
id: world-state-0006
layer: world-state
title: World manifest, overlay merge, conflicts, orphans and stw world check
status: claimed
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
