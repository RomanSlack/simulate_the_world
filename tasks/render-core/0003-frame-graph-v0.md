---
id: render-core-0003
layer: render-core
title: "Frame graph v0: pass registration, ordering, transient resources, dispatch guard"
status: review
owner: claude-agent-render
branch: render-core/0002-0004-gpu-context-graph-vis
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

## Result (claude-agent-render, 2026-12-10)

- Ordering: unit tests (`src/graph.rs`) and a GPU test (consumer registered first) pass. The rule is three phases per resource (pure writers, read-writers, pure readers); same-phase passes keep registration order. A first version also ordered same-phase writers by registration, which created a false cycle between the visibility raster and resolve passes (both clear `vis.depth`); dropped.
- Dispatch guard: panic in debug, `FrameReport::guard_violations` in release; tests for both.
- Aliasing: `transients_with_disjoint_lifetimes_alias` asserts that two buffers with disjoint lifetimes share one allocation and an overlapping one does not. Textures alias only with identical size and format (wgpu cannot alias different textures without `wgpu-hal`).
- **Not met / not verifiable:** 32-pass record and submit took 0.34 ms p50, 2.26 ms p99 at load average 29 to 30 (15,000 frames, `rc-bench record`). The criterion needs load <= 8, which this machine did not reach today. Leave this task in review until someone reruns `tools/gpu-lock target/release/rc-bench record` on a quiet machine; if p99 is still over 0.3 ms, profile `begin_compute_pass` plus the timestamp writes per pass first.
