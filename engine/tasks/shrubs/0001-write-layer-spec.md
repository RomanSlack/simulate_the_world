---
id: shrubs-0001
layer: shrubs
title: Write the layer spec (reach M1)
status: review
owner: claude-agent-rock1
branch: shrubs/0001-layer-spec
claimed_at: 2026-12-12
depends: []
metric: maturity/shrubs (M0 to M1)
---

## Goal

Create `layers/shrubs/README.md` from [layers/_TEMPLATE.md](../../layers/_TEMPLATE.md) so this layer reaches **M1 (Specced)** in [LAYERS.md](../../LAYERS.md).

## Context

- This layer is required for The Dive (see [README.md](../../../README.md)).
- Architecture: [docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md), especially scale bands (section 3), the refinement tree (section 4), and layers as plugins (section 7).
- Start from the research: docs/research/03-earth-data-salt-lake-valley.md (section 2).
- Read the specs of layers this one depends on, if they exist yet.

## Acceptance criteria

- Every template section is filled in. "What reality looks like" has real numbers with cited sources.
- The representation table covers every band this layer lists in LAYERS.md, with a handoff for each band boundary.
- The Outputs (contract) section is concrete enough that a dependent layer could code against it.
- Budgets fit the frame plan in ARCHITECTURE.md section 6 (or propose a change with reasoning).
- At least 3 metrics, each tied to a bench scene or camera path, at least one of them a physics or data-accuracy test rather than a perceptual score.
- 3 to 8 follow-up task files created in `tasks/shrubs/` that would take the layer to M2, each small and tied to a metric.
- LAYERS.md row updated to M1.
- No em-dashes.

## Notes

- 2026-12-12: reopened and assigned by the lead (vv014 lower slopes are the largest visual gap). Spec in `layers/shrubs/README.md`; follow-ups shrubs-0002 to 0007; data-pipeline-0013 (NEON REDB spectra); ADR 0031 (3 to 6 m canopy in oak and maple communities, proposed). Code waits on materials-0008.
