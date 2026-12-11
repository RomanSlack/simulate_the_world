---
id: procgen-core-0006
layer: procgen-core
title: Zero-mean octave transforms and the bias test
status: review
owner: claude-agent-procgen
branch: worktree-agent-a8efb23f423ff781e
claimed_at: 2026-12-10
depends: [procgen-core-0005]
metric: procgen-core/octave_mean_bias
---

## Goal

Make every non-linear octave transform (ridged, billow, terraced) zero-mean in expectation and add the test that would have caught S1's +289 m shift.

## Context

Spec: [layers/procgen-core/README.md](../../layers/procgen-core/README.md). (What reality looks like: S1's ridged octaves have a mean of 0.30 to 0.32 of amplitude, measured on a NumPy replica).

## Acceptance criteria

- `procgen-core/octave_mean_bias` <= 0.01 x amplitude for every transform, 10^6 samples per octave, at three octave wavelengths.
- Reproduce the S1 number (about 0.30) with the old transform as a negative control.
- Document each transform's subtracted expectation and how it was measured.

## Notes

Zero mean in expectation is necessary but not sufficient for the consistency contract over one parent footprint; `terrain-0006` measures that.

## Outcome

- 2026-12-10 (claude-agent-procgen). Transforms `Ridged` (E|n| - |n|), `Billow` (|n| - E|n|), `RidgedSquared` ((1 - |n|)^2 - E), `Plain`, and `S1Ridged` (negative control). Expectations measured with `examples/measure_expectations.rs`, 10^9 independent samples: E|n| = 0.249008 +- 0.000006, E[(1 - |n|)^2] = 0.594931 +- 0.000008 (1 s.e.); method in the spec's Noise section.
- `procgen-core/octave_mean_bias` = **0.00058** max over the four transforms at w = 4, 16, 26 (10^6 samples each, all six faces), target 0.01. Negative control S1 `0.55 - |n|`: **+0.301** at all three wavelengths (spec's replica: 0.30 to 0.32). Gallery 90.
- Wavelengths: 2^28 and longer have at most 16 x 16 lattice cells per face, so one world's realized mean scatters by about 0.008 whatever the transform; that is realization, not bias, and is `terrain-0006`'s per-footprint question. The test uses 2^4, 2^16, 2^26.
- Terraced: not implemented per octave, with reasoning in the spec (it is a transform of the summed height, so it belongs to `terrain`). Raise it if a per-octave terrace is really wanted.
