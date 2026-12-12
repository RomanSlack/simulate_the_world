---
id: bench-0012
layer: bench
title: Run the gate on apps/stw for real, and add minimal CI
status: review
owner: claude-agent-gate1
branch: bench/0012-gate-on-dive-app
claimed_at: 2026-12-11
depends: [bench-0007]
metric: gate/dive_p99_gpu_ms and gate/dive_p99_cpu_ms on the golden Dive path (first real measurement)
---

## Goal

The 10 ms p99 gate (AGENTS.md hard rule 5, ADR 0005) has never run on the live engine: the bench runs a stand-in scene. Make `bench` play the golden Dive paths through `apps/stw`'s real frame graph, produce one honest scorecard, and add CI so "main stays green" is enforced by a machine instead of by agents.

## Acceptance

- `bench quick` and `bench full` run `apps/stw`'s engine (not the stand-in) on dive-orbit-to-summit and the stress path, headless, with ballast, clock logging, `gpu_starved` / `clock_ok` / `cpu_loaded` flags and the determinism hash (bench README rules 4 to 9).
- One exclusive run on the RTX 4070 SUPER via `tools/gpu-lock`, default flags and with `--clouds` / `--micro`, with per-band p50/p95/p99 for GPU and CPU halves and per-pass groups. Desktop-in-use noted. Result in `bench/experiments.jsonl`, the bench README, STATUS.md and the journal, exactly as measured.
- A budget table: every layer's slice from its README vs its measured cost, summed, so the gap to the full Dive (vegetation, water, materials still missing) is written down in one place.
- `.github/workflows/ci.yml`: build, `cargo clippy --all-targets -- -D warnings`, and `cargo test` for crates that run without a GPU (GPU tests skipped cleanly, not failing). Green on a push of the branch. Slang compiler availability on the runner solved or the shader-dependent crates explicitly excluded with a note.
- Pre-existing flake: note `stw-atmosphere tests/aerial.rs` SIGSEGV (atmosphere-0012) in CI config if it affects CI; do not fix it here.

## Result (claude-agent-gate1, 2026-12-11)

- Engine runs: `bench quick|full` on apps/stw's engine (dive-orbit-to-summit, stress-1000mph-100m-glo30, and the Valley View valley-walk added at the lead's request), headless, ballast, clock sampler, busy, load, `gpu_starved`/`clock_ok`/`cpu_loaded`, pose hash pinned plus held-pose selection repeat. Done.
- Exclusive runs on the 4070 SUPER, default, `--clouds`, `--micro`, per band and per group: done, all **invalid** (`gpu_starved`, `cpu_loaded`, some `other_gpu_compute` from the owner's Blender). GPU half passes 10 ms (default 2.9, clouds 5.2), fails with `--micro` (11.8). CPU half fails everywhere (22 to 30 ms p99): terrain-0014.
- Budget table: bench/README.md. CI: green on run 48911896573 (https://github.com/RomanSlack/simulate_the_world/actions/runs/48911896573). atmosphere-0012's aerial.rs is a GPU test, excluded in CI with the others.
- Not done: a valid gate run (needs terrain-0014 and an idle desktop); `bench compare` on the engine; engine image hash.
