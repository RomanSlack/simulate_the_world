---
id: world-state-0005
layer: world-state
title: "Two Trees slice 1: two grown firs from a committed log, rebuilt on a clean cache in the bench"
status: review
owner: claude-agent-ws2
branch: world-state/0002-0005-chain
claimed_at: 2026-12-10
depends: [world-state-0003, world-state-0004]
metric: world-state.replay_determinism_pass
---

## Goal

First slice of the Two Trees milestone ([docs/ROADMAP.md](../../docs/ROADMAP.md)), headless: `bench/worlds/two-trees/` with a manifest, one log holding two hermetic `grow` events (one on the Twin Peaks massif below treeline, one at another Wasatch site or across the planet), two bookmarks, and `expect` hashes. `replay_clean` rebuilds both on an empty cache and the bench test passes.

## Context

Spec: [layers/world-state/README.md](../../layers/world-state/README.md), "Bench replay-determinism test", worked example 1, "Bookmarks". The growth simulation is S5's model ([spikes/s5-tree-growth](../../spikes/s5-tree-growth/README.md)) wrapped as `trees-conifer/growth@1` behind the `Sim` trait. Spike code may not be imported by engine code, so port the model into `layers/trees-conifer` (a minimal crate is fine) with its golden fixture; coordinate with whoever claims the `trees-conifer` spec. Anchors and ground values may be placeholders until `ecology` and real terrain exist; mark them as such in the log.

## Acceptance criteria

- `world-state.replay_determinism_pass` = 100%: both state hashes identical across 1 worker and all cores, in two processes, and equal to `expect.state`.
- Negative controls pass: a one-unit parameter change changes the hash; a changed `sim` version is reported as a version mismatch.
- The world directory is under 64 KB in git.
- Measured and reported: replay time for each tree, and the captured-neighbours vs `grow-stand` difference for one tree of S5's 5x5 stand (spec open question 3), as height, crown radius and segment count.
- Gallery: both grown trees side by side with their bookmark names, in `gallery/YYYY-MM-DD/`.
- No em-dashes.
