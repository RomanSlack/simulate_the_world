---
id: procgen-core-0003
layer: procgen-core
title: CellKey topology with an S2 oracle
status: review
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

## Outcome

- 2026-12-10 (claude-agent-procgen): implemented in `layers/procgen-core/src/key.rs` and `shaders/procgen.slang` (face table cited to `FaceUVtoXYZ`, `s2coords.h` lines 368 to 381, commit eeec3e4). Oracle: Rust `s2` crate 0.2.0 (port of S2's Go library; independent code with float-based face wrapping and lookup-table Hilbert encoding). `key_topology_s2_mismatch` = 0 on all 32,766 keys of levels 0 to 6 and on 10^6 random keys of levels 7 to 30 (31% on face edges or corners): S2 id, parent, children, the 4 edge neighbours, and a rotation check that uses only oracle topology. Levels 31 and 32 pass consistency (neighbour of neighbour with inverse rotation, parent of child, refinement commutes with neighbours, footprints, packing round trips, canonicalization idempotent). GPU (Slang -> SPIR-V -> naga) vs CPU on 10^6 keys incl. every corner and edge-midpoint cell of every face at levels 0 to 32: 0 mismatches on the RTX 4070 SUPER and on llvmpipe. The SPIR-V declares no Int64/Float64 capability (test).
- Spec gap found and fixed: two cube corners, (-1, 1, -1) and (1, -1, 1), are (max, 0) or (0, max) on all three of their faces, so no face can hold them with u32 coordinates. `canonicalize` gives them reserved faces 6 and 7 (i = j = 0). All 12 edges pair a 0 side with a 2^32 side, so edge ownership ("both coordinates below 2^32") is unique.
