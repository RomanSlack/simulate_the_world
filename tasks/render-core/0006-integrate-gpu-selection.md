---
id: render-core-0006
layer: render-core
title: "Integrate GPU-driven node selection from spike S1b"
status: blocked
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [spikes-s1b, render-core-0005]
metric: render.cpu_selection_ms
---

## Goal

Turn S1b's GPU selection (screen-space-error traversal, missing-node requests) into the render-core selection pass with the `select.requests` readback ring.

## Context

Blocked until spike S1b reports. S1 measured naive CPU selection at 5 to 14+ ms per frame. S1b targets CPU under 1 ms and GPU selection under 0.5 ms.

## Acceptance criteria

- CPU time for selection on `stress-1000mph-100m` p99 <= 1.0 ms (load average <= 8).
- GPU selection pass p99 <= 0.5 ms at the stress case.
- Requests arrive in priority order; at most 4,096 per frame; no frame waits on readback.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.

## Notes

Revise the spec's (S1b) items when this lands.
