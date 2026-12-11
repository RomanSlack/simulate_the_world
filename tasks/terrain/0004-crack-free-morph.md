---
id: terrain-0004
layer: terrain
title: Crack-free LOD transitions with CDLOD-style morphing
status: claimed
owner: claude-agent-terrain3
branch: terrain/0004-crack-free-morph
claimed_at: 2026-12-11
depends: [terrain-0003]
metric: terrain/crack_px_max
---

## Goal

Make shared edges between clusters of different levels match exactly by morphing vertices toward the coarser surface near cluster borders, with the last octave's weight on the same morph factor.

## Context

Spec: [layers/terrain/README.md](../../layers/terrain/README.md). (How heights are produced, point 7). S1 had no crack handling and a hard octave cutoff.

## Acceptance criteria

- `terrain/crack_px_max` = 0 on all Dive paths and on the new `terrain-face-edge` scene (flight across the face 4 / face 2 edge).
- `terrain/pop_px_p99` reported (target <= 0.5 px).
- Skirts only if morphing alone fails at face edges; document why.

## Notes

Measure cracks by rendering with a vivid background and counting background pixels that should be covered.
