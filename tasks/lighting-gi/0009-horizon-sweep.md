---
id: lighting-gi-0009
layer: lighting-gi
title: "Horizon pages by per-direction sweep: generation within 0.10 ms per frame on the Dive"
status: claimed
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
