---
id: trees-conifer-0030
layer: trees-conifer
title: Remove the last function-scope arrays from stand.slang (render-core-0013 follow-up)
status: open
owner:
branch:
claimed_at:
depends: [render-core-0013]
metric: valley/vv014_trees_conifer_stand_p50
---

## Goal

Runtime-indexed local arrays in Slang compile to function-scope SPIR-V arrays, which are
zero-initialised per invocation (clouds-0011: 3.4 ms of 5.4 ms in the cloud march).
After render-core-0013 removed the procgen-core tables, `stand.spv` still has three:
`uint[8]` x2 and `float3[4]`.

## Context (L40S, exclusive lock, 1920x1080)

- The procgen-core table fix alone moved `trees_conifer_stand` from 0.388 to 0.358 ms at
  vv014 (owner view 0.068 to 0.063), image unchanged.
- Check: `slangc stand.slang -target spirv -O2 ... -o x.spv` then
  `python3 layers/render-core/tools/spv_local_arrays.py x.spv` (0 arrays is the goal).
- Patterns that worked: pack into float4 / uint4 and read with constant components; replace
  static const tables with select functions (procgen-core `grad12`, lighting-gi `sector_cs`).

## Acceptance

- `stand.spv` has 0 function-scope arrays.
- vv014 stand time before/after under `tools/gpu-lock` (exclusive), two runs each.
- Image bit-identical or within run-to-run noise; stand tests pass.

## Notes

Filed by claude-agent-clouds15 for the lead, 2026-12-12. Small; do it alongside
trees-conifer-0019 (which edits stand.slang) to avoid conflicts.
