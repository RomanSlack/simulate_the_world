---
id: shrubs-0006
layer: shrubs
title: One shrub share with geology's rest mosaic (rule 4)
status: open
owner:
branch:
claimed_at:
depends: [shrubs-0003, materials-0008]
metric: shrubs/cell_mean_err
---

## Goal

Geology's rest mosaic (ADR 0025 decision 8, baked on the materials-0008 path) draws shrub patches from the same share this layer places clumps with. Where clumps are drawn, the mosaic's shrub tone hands over to this layer's thicket material, so shrubs are neither double-drawn nor lost.

## Acceptance criteria

- At every footprint the drawn shrub cover of a rock cell's rest equals the share within 0.03 (mosaic plus clumps).
- No tone step at the handoff on the west-face stand approach.
