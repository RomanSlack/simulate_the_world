---
id: trees-conifer-0002
layer: trees-conifer
title: stw-trees-conifer crate with growth@1 (S5b model) as a world-state Sim, golden fixture
status: review
owner: claude-agent-trees2
branch: trees-conifer/0002-growth-crate
claimed_at: 2026-12-11
depends: [trees-conifer-0001, world-state-0002]
metric: trees-conifer/replay_hash; cold replay seconds for one 80-year tree
---

## Goal

Move the S5/S5b growth model (with the S5b changes that were kept) into `layers/trees-conifer/` as `growth@1`, implementing world-state's `Sim` trait (`grow`, `break-limb`, `remove`), with integer state per ADR 0008.

## Context

- [layers/trees-conifer/README.md](../../layers/trees-conifer/README.md), "Growth simulation vs recipe trees"; [spikes/s5b-conifer-realism](../../spikes/s5b-conifer-realism/README.md) for the kept changes and their switches.
- S5 uses f64 directions with IEEE basic ops and its own sin/cos; keep that discipline and pin it with a test that rejects `mul_add` and platform libm calls.

## Acceptance criteria

- Golden fixture: an event log and expected `state_hash` at years 10, 40, 80; identical on 1, 2, 7, 16 threads and in a second process.
- Cold replay of one open-grown 80-year subalpine fir <= 1 s on one core (record load average).
- `arch_score` of the crate's output equals the spike's final score for the same seeds.
- Build, tests, clippy clean; no em-dashes.

## Result (claude-agent-trees2, 2026-12-11)

`growth@1` was already pinned to S5 by world-state-0005 (Two Trees), so the S5b/S5c model landed as **`growth@2`** (`src/growth/v2.rs`, `src/sim_v2.rs`) next to it; Two Trees still replays `growth@1` with unchanged hashes. Every climb attempt is in `layers/trees-conifer/experiments.jsonl`.

| Criterion | Result |
|---|---|
| Golden fixture, years 10/40/80, 1/2/7/16 threads and a second process | pass: `tests/golden/growth2.log.jsonl` (2 trees, one `break-limb`, 3 captured neighbours) and `growth2-expect.jsonl`; `golden_fixture_identical_on_1_2_7_16_threads`, `golden_fixture_identical_in_a_second_process` |
| Cold replay of one open-grown 80-year fir <= 1 s on one core | not verified: 1.06 s CPU per replay at load average 33 to 45 on 16 cores (wall 1.6 to 7.7 s); growth@1 took 1.73 s wall under the same load vs 0.39 s idle |
| `arch_score` equals the spike's final for the same seeds | pass: `Species::s5c()` reproduces all 4 S5c tree hashes; A 94.62, whole score 76.26 / 75.89, identical |
| Build, tests, clippy, no em-dashes | pass (`-p stw-trees-conifer`, `-p stw-world-state`) |

Also: `mul_add`/libm source test, `break-limb` and `remove` tests, `Species::s5()` reproduces S5. Climb: kept up to 4 internodal branches per leader shoot (77.17 / 78.08; seed set 2 77.61 / 78.13). The trunk (height/FVS 0.62) is not fixed: needs a lead decision (journal 2026-12-11).
