---
id: terrain-0007
layer: terrain
title: Measure the roughness spectrum of Wasatch lidar
status: review
owner: claude-agent-data
branch: worktree-agent-ad52a2f351876c825
claimed_at: 2026-12-10
depends: [terrain-0001]
metric: terrain/spectrum_slope_err
---

## Goal

Measure the height power spectrum of UGRC 0.5 m lidar over representative terrain classes (benches, foothills, alpine talus, valley floor), to give procedural refinement a measured target instead of an assumed fractal slope.

## Context

Spec: [layers/terrain/README.md](../../layers/terrain/README.md). (What reality looks like: no measured spectrum in our notes). Data: [research 03 section 1b](../../docs/research/03-earth-data-salt-lake-valley.md).

## Acceptance criteria

- Spectral slope and amplitude per terrain class over wavelengths 1 m to 1 km, with uncertainty, written to `docs/research/` as a short note with plots in the gallery.
- Defines `terrain/spectrum_slope_err` as a validation that can actually be run: downsample the lidar to 4 m, refine it back to 0.5 m with the procedural octaves, and compare that spectrum's slope with the real 0.5 m lidar over 1 to 4 m wavelengths. Target set from the measured uncertainty.
- Reports whether one slope extrapolates plausibly below 0.5 m (where no data exists), or whether that range must be judged against photos instead.
- Data stays under `$STW_DATA`; only results and plots in the repo.

## Notes

This is Python pipeline work; it does not need the engine.
