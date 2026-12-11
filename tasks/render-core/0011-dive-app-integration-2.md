---
id: render-core-0011
layer: render-core
title: Dive app integration round 2 (celestial sky, then atmosphere limb, clouds, sun visibility as they merge)
status: claimed
owner: claude-agent-skeleton3
branch: render-core/0011-dive-integration-2
claimed_at: 2026-12-11
depends: [render-core-0010, celestial-0007]
metric: dive/frame_p99_ms
---

## Goal

Plug the layer passes finished today into `apps/stw` so the live Dive shows them, one pass per commit, each with a before/after still and timing.

1. `celestial.sky` (celestial-0007, merged): follow the integration note in the 0007 log entry of `layers/celestial/README.md`.
2. As each lands on main, in this order: atmosphere-0006 orbit limb, lighting-gi-0004 sun visibility (mountain shadows on terrain), clouds-0006 raymarch pass. Each layer agent leaves an integration note in its README log.

## Acceptance

- Each integrated pass runs in the app on the golden path `dive-orbit-to-valley-wgs84` with no validation errors.
- Per-group GPU timings within each layer's budget, or the overshoot reported with numbers.
- Before/after stills per pass in `gallery/2026-12-11/` (or the day you finish), and one live-engine recording of the full dive at the end.
- `cargo clippy -p stw-app --all-targets -D warnings` clean, `stw-app` tests pass.

## Notes

Showcase footage comes from the live engine only (AGENTS.md, Gallery).
