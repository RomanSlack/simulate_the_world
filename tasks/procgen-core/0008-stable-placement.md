---
id: procgen-core-0008
layer: procgen-core
title: Refinement-stable jittered placement
status: review
owner: claude-agent-procgen2
branch: worktree-agent-a501f9e635bc44bf5
claimed_at: 2026-12-10
depends: [procgen-core-0004]
metric: procgen-core/placement_moves
---

## Goal

Implement `candidates` and `survives` so that instances placed at a layer's fixed placement level never move or change identity when the view refines, and coarser views thin by hash order.

## Context

Spec: [layers/procgen-core/README.md](../../layers/procgen-core/README.md). (Placement). Reference: Horizon Zero Dawn GPU placement (research 02 section 4).

## Acceptance criteria

- New scene `procgen-placement-zoom`: zoom from B2 to B4 over a fixed patch with a density gradient.
- `procgen-core/placement_moves` = 0 (no instance changes position or `ObjectKey`).
- Candidate offsets are integers in finest units (no float positions anywhere in placement).
- Measured: placed density matches the input density within 2% over 10^4 cells.

## Notes

Placement on float density fields is subject to the flip caveat in the spec; report flips CPU vs GPU.
