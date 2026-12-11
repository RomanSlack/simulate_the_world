---
id: spikes-s0
layer: spikes
title: "S0+S3: first light, frame timing, orbit-to-micrometer precision"
status: claimed
owner: claude-lead
branch: main
claimed_at: 2026-12-10
depends: []
metric: spike verdict (pass/fail) + p99 frame time of the trivial scene
---

## Question

Can a Rust + wgpu renderer fly a camera from 10^7 m to 10^-5 m above a planet surface with no visible jitter or z-fighting, using f64 world positions on the CPU and anchor-relative f32 on the GPU, while logging per-frame GPU time to JSONL headlessly?

## Acceptance

- Headless render of a log-zoom path at 1920x1080, per-frame GPU timestamps written to JSONL, p50/p95/p99 summary.
- Contact sheet at each decade of distance shows a stable, correctly scaled surface grid.
- Analytic screen-space error of the f32 path stays under 0.1 px at every decade.
- Findings recorded in the journal. Code stays in `spikes/s0-first-light/`.
