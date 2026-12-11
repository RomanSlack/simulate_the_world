---
id: procgen-core-0005
layer: procgen-core
title: Integer-lattice gradient noise with derivatives (S1 generalized)
status: review
owner: claude-agent-procgen
branch: worktree-agent-a8efb23f423ff781e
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

## Outcome

- 2026-12-10 (claude-agent-procgen; claimed and finished in one session on the same branch). `src/noise.rs` (f64 reference `gnoise_ref`/`fbm_ref`, f32 `gnoise`/`fbm`) and the Slang twin.
- `procgen-core/noise_cpu_gpu_max_err` = **3.1e-7** x amplitude (RTX 4070 SUPER) and **3.8e-7** (llvmpipe) over 10^7 samples, w = 1 to 32 (wavelengths 2 to 2^32 units), target 1e-6. fbm with 24 octaves, morph 0.37 and all transforms: 2.2e-7 of the amplitude sum.
- First design missed the tolerance: the textbook quintic fade loses about 1e-6 near t = 1 (6t^2 - 15t + 10 cancels as -9 + 10), giving 2.0 to 2.5e-6 at every wavelength on the CPU f32 path. Fixed by evaluating 1 - fade(1 - t) for t > 0.5 and dfade as 30 (t (1 - t))^2 (gallery 92).
- Analytic derivatives vs central differences of the f64 reference: max 1.4e-5 per wavelength (criterion 1e-4 relative). GPU derivatives vs f64: 1.4e-6 per wavelength.
- Continuity across lattice cell boundaries: f64 jump 1.1e-15; f32 jump beyond slope x distance 1.8e-7 (tolerance 1e-6).
- `procgen-core/noise_gevals_per_s` = **1.83 x 10^10** (naga default; 1.80 x 10^10 with loop bounding off, no gain on this kernel), target 5 x 10^9. Includes the per-octave seed (two pcg4d) per point.
- Found: lattice-aligned creases in ridged fbm (gallery 91); see spec open question 7.
