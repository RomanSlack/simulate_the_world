---
id: water-lakes-0005
layer: water-lakes
title: "Fetch-limited wave cascades and wind coupling in the shared water_surface module"
status: claimed
owner: claude-agent-lakes
branch: water-lakes/0005-waves-wind
claimed_at: 2026-12-12
depends: [ocean-0002, water-lakes-0003]
metric: lakes.wave_stats_err
---

## Goal

Build the shared wave machinery first for lakes: fetch-limited JONSWAP peak plus Elfouhaily short waves, Hasselmann spreading, TMA depth limitation; three FFT cascades of 256^2 (Tessendorf 2001) with tile lengths from fetch; amplitudes and phases from `procgen-core` hashes of integer wavevector indices; dispersion quantized to omega0 = 2 pi / 2,048 s with `t mod 2048 s` reduced exactly from `SimTime`; resolved slope variance per footprint feeding the slope budget; zero-mean gust modulation and slick roughness.

## Acceptance criteria

- `lakes.wave_stats_err`: Hs and Tp of the generated field vs the Hasselmann 1973 fetch laws for (5 m/s, 1 km), (10 m/s, 10 km), (10 m/s, 50 km), deep water, over 600 s of `SimTime`: **<= 10%**.
- `water.mss_vs_coxmunk`: generated plus BRDF residual within 5% of Cox-Munk at 2 to 15 m/s; residual never negative.
- `lakes.lod_radiance_delta` on `bench/scenes/lakes/lod-pair-gsl` (explicit waves from 1 km vs BRDF from 30 km): <= 3% mean, <= 8% p95.
- `water.waves` GPU time p99 <= 0.1 ms under `tools/gpu-lock` with clocks verified.
- CPU and GPU fields agree within the continuous tolerance; same field at the same `SimTime` on rerun (hash of quantized CPU field). No em-dashes.
