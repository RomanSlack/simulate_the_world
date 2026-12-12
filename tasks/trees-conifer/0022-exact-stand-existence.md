---
id: trees-conifer-0022
layer: trees-conifer
title: Bit-identical stand crown existence beyond 1 km (integer inputs on CPU and GPU)
status: open
owner:
branch:
claimed_at:
depends: [trees-conifer-0020, terrain albedo-texel contract (ADR to be written)]
metric: CPU twin vs GPU readback of stand crown existence on a 1 km patch, exact match
---

## Goal

The stand decides whether each lattice crown exists from per-pixel June cover (rendered albedo: surface over den, with micro-detail and the material ratio) and a continuous clump noise. That is a discrete decision from continuous values, a pre-existing rule-3 gap (ADR 0026, decision 3). Make it bit-identical:
- the stand reads terrain's 30 m albedo texel at each crown's cell (needs a terrain contract for the atlas and page table);
- cover is unmixed with integers through an LUT shared with the CPU (`near` placement already does this);
- clump membership comes from integer noise.

## Acceptance

- A GPU readback of crown existence on a 1 km patch equals the CPU twin exactly, on the L40S and the reference machine.
- vv014 and the owner view stay unchanged within noise (forest-pixel mean, shade fraction).
- Cost within the stand's budget.

## Notes

Opened 2026-12-12 at the lead's request. Do not start before the terrain contract exists.
