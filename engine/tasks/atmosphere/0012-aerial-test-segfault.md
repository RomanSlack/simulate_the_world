---
id: atmosphere-0012
layer: atmosphere
title: Intermittent SIGSEGV in tests/aerial.rs when its 4 GPU tests run in parallel
status: open
owner:
branch:
claimed_at:
depends: [atmosphere-0006]
metric: tests/aerial pass rate over 20 parallel runs on the L40S
---

## Goal

After the atmosphere-0006 re-merge (2026-12-11), `cargo test -p stw-atmosphere --test aerial` on the L40S pod crashed with SIGSEGV in 2 of 6 runs with default (parallel) test threads; 3 of 3 serial runs (`--test-threads=1`) passed, and the full stw-atmosphere + stw-ocean suite passed serially (46/0). Not known whether it predates 0006. Find the cause (several wgpu devices created concurrently, a shared static, or the new column table) and fix it, or make the tests share one device.

## Acceptance

- 20 of 20 parallel runs pass on the L40S; cause written in the README log.

## Notes

- 2026-12-25 (audit-atmosphere): the five tests of `tests/aerial.rs` share one device now, which removes both suspects (devices created in parallel, driver unloaded under a live thread; see the README log). Passes on software Vulkan. Still to do: 20 parallel runs on the L40S. If they pass, do the same in `sky.rs`, `orbit.rs`, `irradiance.rs` and `gpu.rs`.
