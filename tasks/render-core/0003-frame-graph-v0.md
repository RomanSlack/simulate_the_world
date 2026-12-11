---
id: render-core-0003
layer: render-core
title: "Frame graph v0: pass registration, ordering, transient resources, dispatch guard"
status: claimed
owner: claude-agent-render
branch:
claimed_at: 2026-12-10
depends: [render-core-0002]
metric: render.cpu_record_ms
---

## Goal

Implement `PassDesc` / `Pass` / `register_pass` as specified: order by declared reads and writes, one wgpu pass per registered pass, transient pool, and the `max_dispatches` guard.

## Context

Spec Outputs section (frame graph API). S2: 2,000 dispatches cost 1 to 6 ms CPU, and many dispatches on one read-write buffer in one pass cost 4.7 ms GPU in barriers; one dispatch per pass was cheap.

## Acceptance criteria

- A test frame of 32 registered passes records and submits in `render.cpu_record_ms` p99 <= 0.3 ms (load average <= 8).
- Ordering test: passes with read-after-write dependencies run in dependency order regardless of registration order.
- A pass exceeding `max_dispatches` fails in debug and is reported in release.
- Transient resources with non-overlapping lifetimes share memory (test asserts aliasing).
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
