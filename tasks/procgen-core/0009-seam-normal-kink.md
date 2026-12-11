---
id: procgen-core-0009
layer: procgen-core
title: Remove the normal kink of face-lattice noise across cube edges
status: review
owner: claude-agent-procgen3
branch: worktree-agent-aa137a49d8f171e63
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

## Result (claude-agent-procgen3, 2026-12-10)

Option 1 chosen by measurement: 3D noise (`noise3`) on an integer ECEF lattice with per-octave random offsets. Kink max 1.9e-6 degrees (was 42.7; blend and warp 34.2 at corners). GPU parity 3.8e-7, S7 consistency 0.007% (2D 0.415%), zero-mean 0.0017, gradient choice integer-only. Throughput 1.09e10 octave evaluations/s (2D 1.46e10). Cross-layer input contract: ADR 0009 (Proposed). Details: procgen-core README (Noise, Metrics, Log), `experiments.jsonl`, gallery 250 to 252.
