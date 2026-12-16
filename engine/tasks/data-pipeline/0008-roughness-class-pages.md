---
id: data-pipeline-0008
layer: data-pipeline
title: Derive roughness class pages and the amplitude table for terrain refinement
status: open
owner:
branch:
claimed_at:
depends: [data-pipeline-0004, terrain-0007]
metric: terrain/spectrum_slope_err
---

## Goal

In the derive stage, classify every data-level cell into the roughness classes of `terrain-0007` and publish a per-class spectral amplitude table, so terrain's procedural octaves below data resolution follow measured statistics instead of an assumed fractal slope.

## Context

`terrain-0007` (docs/research/05-wasatch-roughness-spectrum.md, pipeline/studies/roughness/) measured spectra per class from 0.5 m lidar. Its class rule is a slope and height proxy on Copernicus 30 m; the pipeline can do better with the lidar itself, the geologic map, and the un-human mask (reconstructed cells get the class of their natural neighbours).

## Acceptance criteria

- Class page (u8 per data cell) in `stw.hpage/1` and the amplitude table (per class: RMS height per octave from 1 m to 512 m, spectral slope below data resolution) in the build manifest.
- `terrain/spectrum_slope_err` on the terrain-0007 validation windows, using the published table for each window's predicted class: within 0.3 of the measured class-table value reported in terrain-0007.
- Classifier agreement with terrain-0007's window labels reported (confusion matrix). No em-dashes.
