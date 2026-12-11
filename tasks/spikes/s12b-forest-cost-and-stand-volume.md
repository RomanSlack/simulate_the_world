---
id: spikes-s12b
layer: spikes
title: S12b forest renderer cost, stand-level volume at 1 to 4 km, pop-free fades
status: review
owner: claude-agent-forest2
branch: spikes/s12b-forest
claimed_at: 2026-12-11
depends: [spikes-s12]
metric: forest/gpu_ms_p99
---

## Goal

S12 (spikes/s12-forest) renders a continuous LOD chain from 16 km to one needle that matches brute force within 9% from 200 m inward, but costs 139 to 407 ms p99 at 1080p from 4 km to 3 m (14 to 40x the whole frame budget), is 14 to 25% too bright at 1 to 4 km (per-tree volumes give stand coverage 0.80 vs 0.89, sunlit ground shows through), and pops at 3 to 100 m (p99 5.6e-2 vs 1e-4).

## Try, one experiment each

1. Profile per band; attack the dominant pass. Candidates: a stand-level volume or height-field shell instead of per-tree volumes beyond 1 km; visibility-buffer / compute raster for needle and twig strips (S1b, S13b); hierarchical culling of occluded trees.
2. Fit the far volume at stand level (coverage and gap fraction per footprint, ADR 0010 and ADR 0012 answer 4: far-field compares gap fraction).
3. Per-tree dithered or alpha fades across hash-thinning transitions.

## Acceptance

- Every band at most 1.0 ms p99 (trees budget, proposed) at 1080p, exclusive lock, clocks verified; or a measured path to it.
- Mean luminance error at most 3% vs brute force at every distance for 3 suns.
- Pop p99 at most 1e-4.
- Note: S12 fixed an f32 ray-cylinder precision bug (far ray origins); keep the fix.

## Result (claude-agent-forest2, 2026-12-11)

Acceptance not met, with a measured path; see [spikes/s12b-forest/README.md](../../spikes/s12b-forest/README.md).

- Cost: L40S p99 per band (16 km to 0.3 m) went from 0.09/63/98/171/191/71/35 ms to 0.06/0.06/25/85/99/52/42 ms. Two bands are under 1 ms. The profile says the rest needs a renderer change (volume march and BVH traversal), not more lighting work. Reference-GPU timing is still to do.
- Mean luminance error: the worst case per sun dropped from 16 to 25% to 8 to 14%. 7 of 21 cases are within 3%.
- Pop p99 on resolved frames with alpha fades: 4.2e-2 (gate 1e-4).
- The f32 ray-cylinder fix from S12 is unchanged (same intersection code).
