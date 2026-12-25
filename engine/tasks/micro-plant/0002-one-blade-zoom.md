---
id: micro-plant-0002
layer: micro-plant
title: One grass blade from 60 cm to its cells in the live engine
status: claimed
owner: claude-agent-flowers
branch: swarm/flowers
claimed_at: 2026-12-24
depends: [flowers-0002]
metric: pass group micro_plant p99 on --scene blade-zoom; view step per frame
---

## Goal

A continuous zoom along one blade, 60 cm to 0.12 mm, with veins, hairs, epidermal cells, stomata and translucency, in nested micrometre frames (ADR 0102).

## Acceptance criteria

- `--scene blade-zoom` runs in the live engine with no representation swap.
- Leaf colour at 60 cm matches the grass layer's blades beside it.
- Lattice addresses are integers; crate tests cover the blade coordinates and the zoom path.
- GPU cost measured under the exclusive lock.
