---
id: ground-litter-0003
layer: ground-litter
title: One owner for the crown density lattice
status: deferred
owner:
branch:
claimed_at:
depends: []
metric: none (contract cleanup, picture must not change)
---

## Goal

The type, the writer and the reader of the crown density lattice live in one crate.

## Context

Today they lie in three places, and only comments hold them together:

- type `Woodland`: `layers/grass/src/lib.rs`
- writer `Floor`, `raster`: `apps/stw/src/duff.rs`
- reader `stand_cover`: `layers/ground-litter/shaders/stand_density.slang`

The app needs `stw-grass` for a type that has nothing to do with grass. The 16 cells per side and the 64 counts per crown are written in both the writer and the reader, and the reader's 96 m limit is only safe for the window the writer places.

Deferred because `ground-litter` has no crate on the swarm branch. `stw-ground-litter` arrives with ADR 0131 (branch `swarm/conifer-near`). That ADR also replaces the study of ADR 0052, the only user of the lattice: if it is accepted, removing all three parts may be the better answer. Decide that first.

## Acceptance criteria

- `Woodland`, `raster` and its two tests are in `stw-ground-litter`; grass and the app import them. Or all three parts are gone.
- With `STW_FOREST_FLOOR=1 STW_FLOOR_DENSITY=1` (if kept) and with neither set, one pose renders the same image before and after.
