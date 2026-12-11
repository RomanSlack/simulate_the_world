---
id: procgen-core-0009
layer: procgen-core
title: Remove the normal kink of face-lattice noise across cube edges
status: claimed
owner: claude-agent-procgen3
branch:
claimed_at: 2026-12-10
depends: [procgen-core-0007]
metric: procgen/seam_normal_kink_deg (median and max; target max <= 1 degree)
---

## Goal

After 0007, noise values are continuous across all 12 cube edges (1.7e-15) but the surface normal kinks (median 3.4, max 43 degrees) because constant-v lattice lines bend up to 30 degrees at edges under any separable cube projection. Visible as creases along face edges in shaded terrain.

## Options to measure (not decided)

1. 3D noise on an integer lattice in planet-fixed coordinates (fixed-point unit-sphere or ECEF position), as the clouds spec uses: no seams by construction; cost is losing pure 2D per-face lattice arithmetic and needing care at extreme depth (finest unit about 2 mm over a 6,371 km radius needs about 32 bits of fraction plus 23 bits of integer: 64-bit fixed point on CPU, split words on GPU).
2. Blend two face-local evaluations in a band near each edge (cheap, but blending changes statistics: must stay zero-mean and keep the S7 consistency metric).
3. Shear-aware unfolding of the lattice near edges.

## Acceptance

- Max normal kink <= 1 degree on the 0007 seam test; value continuity and CPU/GPU agreement preserved; throughput >= 5e9 octave evaluations/s; S7 consistency metric not worse; integer-only discrete decisions preserved (AGENTS rule 3).
