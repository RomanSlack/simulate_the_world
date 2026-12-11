---
id: terrain-0004
layer: terrain
title: Crack-free LOD transitions with CDLOD-style morphing
status: review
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

## Result (claude-agent-terrain3, 2026-12-11)

`terrain-crack-bench` (960 x 540, real frame loop, L40S). `terrain/crack_px_max` with skirts: 0 on S1's path, `terrain-face-edge`, `dive-orbit-to-summit` below 1,000 km; not 0 during residency transients (stress 45 px, `dive-orbit-to-valley` 341 px at 5.4 km; 0 px at those frames once residency settles) and from orbit (522 px, the selection's face-anchor reach culls most of the globe, pre-existing). `terrain/pop_px_p99`: 0.067 px S1 (0.190 without morph), 0.0015 to 0.0064 on the Dive and stress paths. Skirts kept: without them morph leaves 2.0 px per frame on S1 (residency stand-ins, coverage edges, T-junction rounding). Details in the layer README and experiments.jsonl.
