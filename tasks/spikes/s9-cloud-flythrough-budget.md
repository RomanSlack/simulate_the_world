---
id: spikes-s9
layer: spikes
title: "S9: one cloud ray marcher from orbit to inside a cumulus, within 1.5 ms p99"
status: review
owner: claude-agent-s9
branch: worktree-agent-a36c35c8520bec53f
claimed_at: 2026-12-10
depends: []
metric: pass.clouds GPU ms p99 per segment; clouds.temporal_err in cloud; slab reflectance error; coverage error per coarse cell
---

## Question

The clouds spec ([layers/clouds/README.md](../../layers/clouds/README.md)) makes three bets. Every band uses one band-limited density function and one ray marcher (no separate 2D orbit layer). Marching runs at half resolution every frame, with temporal reuse. For fly-through, the near segment of each ray is marched without reuse. Nobody has shown that combination working from whole-disc orbit to inside a cloud. Four unknowns:

1. **Cost.** Does it fit 1.5 ms p99 at 1920x1080 on the RTX 4070 SUPER in each of: (a) whole disc from 10,000 km, (b) the limb from 400 km, (c) grazing view just above a broken cumulus layer at 5 km, (d) inside cloud at 447 m/s and at 13.4 km/s (R_max at 3 km)? Does it fit 0.6 ms for (e) looking up from the ground? The spec's bottom-up estimate is about 1.2 ms before empty-space skipping and early termination, so the margin is thin.
2. **Temporal quality.** With the near segment split at D_near = clamp(50 |v| dt, 0, 5 km): how bad are ghosting and flicker on cloud entry, inside, and on exit, compared with a converged non-temporal render?
3. **Lighting accuracy.** How large is the error of Wrenninge's multiple-scattering octaves on homogeneous slabs (tau 1 to 64), before and after fitting (a, b, c)?
4. **Consistency.** Does the coverage-preserving threshold (noise above F^-1(1 - f)) reproduce the coarse cloud fraction per cell? Does the B0 configuration match the B2 configuration's mean reflectance?

## Setup

A standalone wgpu + Slang program like S1/S1b:
- Planet: a sphere (R = 6,371 km) with flat-coloured ground.
- Weather: a synthetic snapshot with one front, one cumulus field over 40.6 N 111.7 W, and one stratocumulus deck.
- Noise volumes generated on the CPU from `procgen-core` seeds.
- Atmosphere: Bruneton or Hillaire transmittance only. A stub is fine; the atmosphere layer is not required.
- Camera path, in the `stw-flight-camera` path format: an orbit dive from 10^7 m at k = 0.46 /s into the cumulus field, then 3 s level in cloud at 447 m/s, then 1 s at 13.4 km/s, then a ground view.

For question 3, write a small CPU Monte Carlo slab integrator (plane-parallel, HG phase g = 0.85, conservative scattering, 10^6 photons per case). It is simple to verify and needs no libRadtran.

## Acceptance

- **Timings** for each segment (a) to (e): p50 and p99 GPU ms per pass. Take them through `tools/gpu-lock` with the GPU kept busy and the graphics clock recorded (NVML every 100 ms; only P0 samples count, per AGENTS.md). Note desktop use and load average.
- **Pass/fail** stated against 1.5 ms (a to d) and 0.6 ms (e). If any segment fails, measure which fallback closes the gap: a 2D optical-depth impostor at B0, 1-in-4 sparse updating, a quarter-resolution march, or a shadow-volume lookup instead of the 6-sample sun march.
- **Temporal:** FLIP of the accumulated frame vs the converged frame, p95 per segment. For (d) at both speeds, also a flicker number: consecutive-frame FLIP minus the same number for the converged sequence.
- **Slab:** reflectance and transmittance error for each tau (1, 4, 16, 64) and sun zenith (0, 60 deg), with the default octaves and after a least-squares fit of (a, b, c).
- **Coverage:** mean and max absolute error of cloud fraction per coarse cell over the synthetic snapshot. Also the reflectance delta between the B0 and B2 configurations over a 50 x 50 km area.
- **Write-up:**
  - contact sheet of the six viewpoints and a short in-cloud frame strip in `gallery/YYYY-MM-DD/`;
  - results in `spikes/s9-cloud-flythrough/README.md`;
  - a journal entry.
- **Recommendation:** keep, change, or replace the spec's Decision 2 and the budget split.

## Result (claude-agent-s9)

Done together with [s9-cloud-raymarch.md](s9-cloud-raymarch.md) (same spike id); results in [spikes/s9-cloud-raymarch/README.md](../../spikes/s9-cloud-raymarch/README.md), not `spikes/s9-cloud-flythrough/`. Not measured from this brief: `clouds.lod_reflectance_delta` (B0 vs B2) and 1-in-4 sparse updating.
