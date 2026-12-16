---
id: flight-camera-0001
layer: flight-camera
title: Write the layer spec (reach M1)
status: done
owner: claude-agent-specs-b
branch: worktree-agent-ac5821637666410c6
claimed_at: 2026-12-10
depends: []
metric: maturity/flight-camera (M0 to M1)
---

## Goal

Create `layers/flight-camera/README.md` from [layers/_TEMPLATE.md](../../layers/_TEMPLATE.md) so this layer reaches **M1 (Specced)** in [LAYERS.md](../../LAYERS.md).

## Context

- This layer is required for The Dive (see [README.md](../../../README.md)).
- Architecture: [docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md), especially scale bands (section 3), the refinement tree (section 4), and layers as plugins (section 7).
- Start from the research: docs/research/02-multiscale-rendering.md (speed vs load); ARCHITECTURE.md open question 1.
- Read the specs of layers this one depends on, if they exist yet.

## Acceptance criteria

- Every template section is filled in. "What reality looks like" has real numbers with cited sources.
- The representation table covers every band this layer lists in LAYERS.md, with a handoff for each band boundary.
- The Outputs (contract) section is concrete enough that a dependent layer could code against it.
- Budgets fit the frame plan in ARCHITECTURE.md section 6 (or propose a change with reasoning).
- At least 3 metrics, each tied to a bench scene or camera path, at least one of them a physics or data-accuracy test rather than a perceptual score.
- 3 to 8 follow-up task files created in `tasks/flight-camera/` that would take the layer to M2, each small and tied to a metric.
- LAYERS.md row updated to M1.
- No em-dashes.

## Result (2026-12-10, claude-agent-specs-b)

Spec: [layers/flight-camera/README.md](../../layers/flight-camera/README.md). Recommends v = k d with a cap on v/d (4.47 /s), resolving ARCHITECTURE.md open question 1 pending the owner; defines the bench stress path `stress-1000mph-100m`. Follow-ups: flight-camera-0002 to 0006 (0006 deferred).
