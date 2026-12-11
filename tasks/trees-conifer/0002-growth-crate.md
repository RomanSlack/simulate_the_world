---
id: trees-conifer-0002
layer: trees-conifer
title: stw-trees-conifer crate with growth@1 (S5b model) as a world-state Sim, golden fixture
status: claimed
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
