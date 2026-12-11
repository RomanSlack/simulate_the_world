---
id: procgen-core-0003
layer: procgen-core
title: CellKey topology with an S2 oracle
status: claimed
owner: claude-agent-procgen
branch: worktree-agent-a8efb23f423ff781e
claimed_at: 2026-12-10
depends: [procgen-core-0001]
metric: procgen-core/key_topology_s2_mismatch
---

## Goal

Implement `CellKey` (parent, child, neighbor across face edges with rotation, footprint, canonicalize, packing, `to_s2_cell_id`) in Rust and the shader language, tested against an S2 implementation.

## Context

Spec: [layers/procgen-core/README.md](../../layers/procgen-core/README.md). (Addressing points 1 to 7).

## Acceptance criteria

- Exhaustive tests at levels 0 to 6 and 10^6 random keys at levels 7 to 30: parent, children, neighbours and `to_s2_cell_id` agree with an S2 library (Rust `s2` crate or Python `s2sphere`): `procgen-core/key_topology_s2_mismatch` = 0.
- Levels 31 and 32 tested by consistency (neighbour of neighbour, parent of child, canonicalization idempotent).
- GPU implementation gives identical packed results to the CPU on 10^6 keys including all 12 edges and 8 corners.
- No u64 arithmetic in shader code.

## Notes

S2's face (u, v) axes differ per face; copy the table from `s2coords.h` and cite the line.
