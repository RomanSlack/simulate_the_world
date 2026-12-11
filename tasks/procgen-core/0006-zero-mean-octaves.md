---
id: procgen-core-0006
layer: procgen-core
title: Zero-mean octave transforms and the bias test
status: claimed
owner: claude-agent-procgen
branch:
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
