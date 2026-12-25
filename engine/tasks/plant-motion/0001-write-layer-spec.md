---
id: plant-motion-0001
layer: plant-motion
title: Write the layer spec (reach M1)
status: review
owner: swarm-wind
branch: swarm/wind
claimed_at: 2026-12-24
depends: []
metric: maturity/plant-motion (M0 to M1)
---

## Goal

Create `layers/plant-motion/README.md` from [layers/_TEMPLATE.md](../../layers/_TEMPLATE.md) so this layer reaches **M1 (Specced)** in [LAYERS.md](../../LAYERS.md).

## Context

- This layer is required for The Dive (see [README.md](../../../README.md)).
- Architecture: [docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md), especially scale bands (section 3), the refinement tree (section 4), and layers as plugins (section 7).
- Start from the research: docs/research/02-multiscale-rendering.md.
- Read the specs of layers this one depends on, if they exist yet.

## Acceptance criteria

- Every template section is filled in. "What reality looks like" has real numbers with cited sources.
- The representation table covers every band this layer lists in LAYERS.md, with a handoff for each band boundary.
- The Outputs (contract) section is concrete enough that a dependent layer could code against it.
- Budgets fit the frame plan in ARCHITECTURE.md section 6 (or propose a change with reasoning).
- At least 3 metrics, each tied to a bench scene or camera path, at least one of them a physics or data-accuracy test rather than a perceptual score.
- 3 to 8 follow-up task files created in `tasks/plant-motion/` that would take the layer to M2, each small and tied to a metric.
- LAYERS.md row updated to M1.
- No em-dashes.

## Notes

- 2026-12-24 (swarm-wind): spec written together with the first live version (ADR 0100, Proposed). Not done: the LAYERS.md row, left to the lead because the swarm lanes may not edit it.
