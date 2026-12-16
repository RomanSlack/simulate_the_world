---
id: atmosphere-0001
layer: atmosphere
title: Write the layer spec (reach M1)
status: done
owner: claude-agent-specs-b
branch: worktree-agent-ac5821637666410c6
claimed_at: 2026-12-10
depends: []
metric: maturity/atmosphere (M0 to M1)
---

## Goal

Create `layers/atmosphere/README.md` from [layers/_TEMPLATE.md](../../layers/_TEMPLATE.md) so this layer reaches **M1 (Specced)** in [LAYERS.md](../../LAYERS.md).

## Context

- This layer is required for The Dive (see [README.md](../../../README.md)).
- Architecture: [docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md), especially scale bands (section 3), the refinement tree (section 4), and layers as plugins (section 7).
- Start from the research: docs/research/02-multiscale-rendering.md (lighting and atmosphere), 04-hill-climbing-and-evaluation.md (sky radiance test).
- Read the specs of layers this one depends on, if they exist yet.

## Acceptance criteria

- Every template section is filled in. "What reality looks like" has real numbers with cited sources.
- The representation table covers every band this layer lists in LAYERS.md, with a handoff for each band boundary.
- The Outputs (contract) section is concrete enough that a dependent layer could code against it.
- Budgets fit the frame plan in ARCHITECTURE.md section 6 (or propose a change with reasoning).
- At least 3 metrics, each tied to a bench scene or camera path, at least one of them a physics or data-accuracy test rather than a perceptual score.
- 3 to 8 follow-up task files created in `tasks/atmosphere/` that would take the layer to M2, each small and tied to a metric.
- LAYERS.md row updated to M1.
- No em-dashes.

## Result (2026-12-10, claude-agent-specs-b)

Spec: [layers/atmosphere/README.md](../../layers/atmosphere/README.md). Physics test: sky radiance vs libRadtran (DISORT, plus MYSTIC for twilight and limb). Budget 0.5 ms (target 0.4). Follow-ups: atmosphere-0002 to 0007.
