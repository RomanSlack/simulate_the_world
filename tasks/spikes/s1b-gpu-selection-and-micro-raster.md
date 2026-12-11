---
id: spikes-s1b
layer: spikes
title: "S1b: GPU-driven tile selection and a compute rasterizer for tiny triangles"
status: review
owner: claude-agent-s1b
branch: worktree-agent-a15612a085a442ca4
claimed_at: 2026-12-10
depends: [spikes-s1, spikes-s2]
metric: CPU ms per frame for selection (target < 1 ms); GPU ms to draw 10-15 M triangles at 2 px (target < 3 ms)
---

## Question

S1 showed live generation is nearly free but (a) CPU-side quadtree selection costs 5 to 14+ ms per frame and (b) hardware rasterization of 2 px triangles costs 4 to 8 ms. Can both move to the GPU within budget?

1. Quadtree selection, frustum culling, and residency requests done in compute shaders (level-by-level traversal or persistent threads), with the CPU only reading back a small list of missing nodes. Target: CPU under 1 ms, GPU selection under 0.5 ms at the S1 stress case.
2. A compute rasterizer for small triangles using 64-bit atomics into a visibility buffer (depth + cluster/triangle id), hardware raster only for large triangles. Target: the S1 2 px case in under 3 ms.

Start from spikes/s1-live-geometry. Use `tools/gpu-lock` for all timing runs. Results in the journal and gallery.
