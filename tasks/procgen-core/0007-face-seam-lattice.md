---
id: procgen-core-0007
layer: procgen-core
title: Seam-free lattice noise across cube-face edges and corners
status: review
owner: claude-agent-procgen2
branch: worktree-agent-a501f9e635bc44bf5
claimed_at: 2026-12-10
depends: [procgen-core-0005]
metric: procgen-core/face_seam_jump
---

## Goal

Make lattice noise continuous across the 12 cube edges and 8 corners by canonicalizing lattice points to one owner face and rotating gradients with the cross-face rotation.

## Context

Spec: [layers/procgen-core/README.md](../../layers/procgen-core/README.md). (Noise, Open questions). The Dive's orbit-to-valley flight may cross the face 4 / face 2 edge at 42.9 N, 233 km north of the valley (computed in the `planet-shape` spec).

## Acceptance criteria

- New scene `procgen-cube-edges`: noise sampled on both sides of every edge and around every corner.
- `procgen-core/face_seam_jump`: value jump 0 (bit-identical shared lattice values) and normal kink <= 1 degree, or the measured kink reported with its cause.
- Corner (valence 3) behaviour documented and tested.

## Notes

If C1 is impossible with the quadratic projection, say so with numbers; `planet-shape` may revisit the tangent projection.
