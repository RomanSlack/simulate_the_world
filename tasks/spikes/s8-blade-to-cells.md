---
id: spikes-s8
layer: spikes
title: "S8: zoom from a grass blade to its cells and stomata in real time"
status: review
owner: claude-agent-s8
branch: worktree-agent-a26966aa68c60a3e2
claimed_at: 2026-12-10
depends: []
metric: GPU ms per frame along a 1 m to 10 um zoom; visual continuity across the handoffs
---

## Question

Bands B5 and B6 (1 m to 10 um) have no known real-time prior art. Can one hero grass blade be rendered continuously from 1 m away down to individual epidermal cells and stomata (about 20 to 50 um) within budget, with no visible handoff between surface shading and explicit cell geometry?

## Acceptance

- Procedural blade (monocot leaf: parallel venation, epidermal cells in files along the blade, stomata in rows, optional trichomes), all seeded from (blade id, cell lattice coordinate), dimensions cited from plant anatomy literature.
- Representation switches at least once (e.g. surface shading with normal detail, then explicit or ray-marched cell geometry) with the switch measured for visual continuity (image difference across the handoff).
- Translucency approximation for the leaf (light through the blade), and a microscope-style look at the smallest scale (shallow depth of field, transmitted light) as an option.
- GPU timing under tools/gpu-lock with clock verification along a logarithmic zoom path; contact sheet and video in the gallery.
