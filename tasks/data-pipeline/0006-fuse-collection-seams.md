---
id: data-pipeline-0006
layer: data-pipeline
title: Fuse stage: per-collection bias on stable ground, feathered blending
status: claimed
owner: claude-agent-pipe2
branch: data-pipeline/0006-fuse-seams
claimed_at: 2026-12-11
depends: [data-pipeline-0003]
metric: pipeline/seam_step_m
---

## Goal

`pipeline/fuse/`: blend overlapping elevation collections into one surface per level, removing each collection's vertical bias (and Copernicus's horizontal shift) estimated on stable surfaces, with a feathered transition instead of a hard seam.

## Context

S4: the 2020 QL1 and 2023 Salt Lake County lidar disagree by 11 cm on flat pavement (NMAD 2.8 cm) after correct geoid handling; Copernicus sits about 2 m off the lidar horizontally and +1.05 m vertically on open valley ground. 2026-12-10 studies: the 2013 Wasatch collection covers the same tile, so tile x43y450 has three collections. Stable surfaces: pavement and buildings are human but they do not move between epochs, which makes them the best control we have (use them for bias only, never as terrain).

## Acceptance criteria

- `pipeline/seam_step_m`: median step across each collection boundary on stable surfaces <= 0.02 m (from 0.11 m), with the bias table written to the build manifest.
- The epoch-change mask (ground that moved between collections, e.g. the gravel pit, 81 m) is excluded from bias estimation and handed to the un-human stage.
- No visible seam in a 1 m hillshade across the 2020/2023 boundary (gallery image). No em-dashes.
