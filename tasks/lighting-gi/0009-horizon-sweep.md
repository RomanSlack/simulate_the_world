---
id: lighting-gi-0009
layer: lighting-gi
title: "Horizon pages by per-direction sweep: generation within 0.10 ms per frame on the Dive"
status: review
owner: claude-agent-light4
branch: lighting-gi/0009-horizon-sweep
claimed_at: 2026-12-11
depends: [lighting-gi-0002]
metric: lighting.horizon_ms_per_frame
---

## Goal

Bring horizon page generation from 0.49 ms per frame mean (5.14 ms p99) on `dive-orbit-to-valley` down to the spec's 0.10 ms amortized budget, without losing the accuracy lighting-gi-0002 reached (`lighting.horizon_err_deg` p99 0.005 to 0.21 deg, L9 to L23).

## Context

lighting-gi-0002 marches every texel's 16 rays independently: up to 910 height samples per ray at L23, about 60 M samples and 2.11 ms per L23 page (RTX 4070 SUPER, full clocks). The spec's method is Timonen and Westerholm 2010: for each azimuth, sweep parallel lines across the height field and keep a convex hull of the profile behind the sweep front, so each texel's horizon costs amortized O(1) per direction instead of O(samples). Read the 0002 section of `layers/lighting-gi/README.md` and its `experiments.jsonl` lines first (what failed: far grid, K = 64, deconvolution).

Things the sweep has to keep from 0002:
- per-texel observer height and the multi-level reach (level L - n over (K/2, K] cells, K = 256), or an equivalent the error bench accepts;
- Earth curvature and refraction (k = 0.13) in the hull test (the hull is over curvature-corrected heights along the line);
- great-circle paths beyond about 2 km (lattice lines drift off the azimuth).

## Acceptance criteria

- `horizon-bench timing` (exclusive `tools/gpu-lock`, clocks recorded) on the Dive arrival pattern: mean <= 0.10 ms per frame, and p99 <= 0.10 ms with a stated amortization (pages per frame, latency in frames).
- `horizon-bench err`: p99 <= 0.25 deg at every level L9 to L23, 10^4 texels x 16 sectors, no level worse than 0002 by more than 0.02 deg.
- `horizon-bench sunvis`: mean and p95 reported at 2, 5, 10, 20 deg; then measure 24 sectors (lead decision 2026-12-11: keep 16 until the sweep exists).
- Every attempt logged in `layers/lighting-gi/experiments.jsonl`.

## Notes

Fallback if the sweep cannot keep accuracy: bake horizon pages offline in the data pipeline (they depend only on measured data pages); estimate disk size per level first.

## Result (claude-agent-light4, 2026-12-11)

Status review with the gate partly met. Details: `layers/lighting-gi/README.md` "Horizon sweep (lighting-gi-0009)", `experiments.jsonl`.

- Accuracy: GPU `lighting.horizon_err_deg` p99 0.0045 (L9) to 0.211 (L23), every level within 0.007 deg of 0002 or better. Sun-disc visibility unchanged; 24 sectors measured (azimuth term at L17, 2 deg: 0.021 vs 0.042).
- Timing, amortized replay (one slice per frame, L9 4 pairs, L10 to L14 2, finer 1; latency 2 to 8 frames per page once at the queue head): L40S mean 0.057, p99 0.100 ms (met). RTX 4070 SUPER (desktop in use) mean 0.062, p50 0.067, p99 0.22 to 0.27 (not met: spikes at every level alike, p90 0.07 to 0.09). The bench's arrival pattern (all 1,644 terrain pages) outruns this throughput: queue latency p50 439 frames.
- Dive app (L40S): `lighting.horizon` p99 0.623 to 0.088 ms, max 1.221 to 0.097, with finer pages (L21); clipmap complete on 2,668 of 4,279 frames (was 4,132).
- Next: rerun the 4070 SUPER timing with the desktop idle to separate interference from data; per-GPU pairs table; level blending for the seam while pages fill (gallery 900); convex-hull sweep for page throughput.
- Offline bake fallback not needed.
