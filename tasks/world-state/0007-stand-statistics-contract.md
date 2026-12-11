---
id: world-state-0007
layer: world-state
title: Summaries to ancestors and the grown-stand statistics contract with trees-conifer
status: deferred
owner:
branch:
claimed_at:
depends: [world-state-0004, trees-conifer-0001]
metric: consistency loss of a grown tree's impostor vs its downsampled mesh
---

## Goal

Implement `Summary` folding up the cell hierarchy, and design with the `trees-conifer` spec how a `grow-stand` over a region publishes stand-structure statistics that the recipe generator consumes, so grown forests can exist without per-tree persistent state. The spec's replay budget shows per-tree state cannot stream at forest density (5 x 10^4 to 2 x 10^5 stems per km^2) at flight speed.

## Context

Spec: [layers/world-state/README.md](../../layers/world-state/README.md), "Consistency" and "Replay cost budget at flight speed". Deferred until `trees-conifer` is specced.

## Acceptance criteria

- A grown tree's B2 impostor driven by its `Summary` matches the downsampled render of its B3 mesh within the tolerance `trees-conifer` sets for recipe trees.
- A grown stand of at least 25 trees seen at 3 km matches its own near-field render's canopy statistics (height, cover) within the same tolerance.
- The contract is written into both layer READMEs (through an ADR if it changes a shared contract).
- No em-dashes.
