---
id: procgen-core-0005
layer: procgen-core
title: Integer-lattice gradient noise with derivatives (S1 generalized)
status: claimed
owner: claude-agent-procgen
branch:
claimed_at: 2026-12-10
depends: [procgen-core-0004]
metric: procgen-core/noise_cpu_gpu_max_err
---

## Goal

Generalize S1's noise into `gnoise` and `fbm`: exact lattice indices from finest-unit integers, the top-24-bit fraction rule for wavelengths above 2^24 units, analytic derivatives, morph-weighted last octave, arbitrary octave tables.

## Context

Spec: [layers/procgen-core/README.md](../../layers/procgen-core/README.md). (Noise). Prior code: `spikes/s1-live-geometry/src/generate.wgsl` (in the main checkout; untracked at the time of writing).

## Acceptance criteria

- CPU f64 reference and GPU f32 implementation; `procgen-core/noise_cpu_gpu_max_err` <= 1e-6 x amplitude over 10^7 samples, including wavelengths from 2 to 2^32 finest units.
- Analytic derivatives match central differences of the f64 reference within 1e-4 relative.
- Throughput microbench reported as `procgen-core/noise_gevals_per_s` (target >= 5 x 10^9 octave evaluations per second on the RTX 4070 SUPER).
- Continuity test: no jump larger than the tolerance across lattice cell boundaries.

## Notes

Face-edge seams are a separate task (0007); here treat one face interior.
