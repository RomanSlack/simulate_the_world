---
id: world-state-0001
layer: world-state
title: Write the layer spec (reach M1)
status: review
owner: claude-agent-worldstate
branch: worktree-agent-a90b03f6f0a447f66
claimed_at: 2026-12-10
depends: [procgen-core-0002]
metric: maturity/world-state (M0 to M1)
---

## Goal

Create `layers/world-state/README.md` from the template, implementing [ADR 0007](../../docs/decisions/0007-world-state-change-layer.md): event log format and storage, replay and caching, simulation versioning, promotion rules, bookmarks, and how generators receive events.

## Acceptance criteria

- Every template section filled. Concrete event schema (with 3 worked examples: grow a tree, break a limb, erode a region).
- Measured or well-sourced estimate of grown-tree size and growth-simulation cost, and the replay cost budget at flight speed.
- Interaction with the addressing ADR (0006) and the generator contract (ADR 0002 amendment) stated explicitly; flag any conflict.
- Replay determinism test defined for the bench.
- 3 to 8 follow-up tasks, including the first slice of the "Two Trees" milestone (docs/ROADMAP.md).
- LAYERS.md row to M1. No em-dashes.
