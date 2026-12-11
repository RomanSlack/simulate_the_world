---
id: data-pipeline-0004
layer: data-pipeline
title: Height page writer (stw.hpage/1) and area-weighted pyramid for the S4 area
status: review
owner: claude-agent-pipe
branch: data-pipeline/0002-0005-chain
claimed_at: 2026-12-10
depends: [data-pipeline-0003, procgen-core-0003, planet-shape-0003]
metric: pipeline/pyramid_consistency_err
---

## Goal

`pipeline/tile/`: write `stw.hpage/1` pages (format in pipeline/README.md, Outputs) for tile x43y450 and the Copernicus N40 W112 tile, from the sample level of each source up to the cube face root, with coarser levels as area-weighted means of finer ones, and a content-addressed package with a manifest.

## Context

Spec: pipeline/README.md (Tile, Package, Outputs). Terrain reads these pages (`terrain-0005`). Cell areas differ by up to 2.087x across a face (`planet-shape`), so plain averaging of four children is wrong.

## Acceptance criteria

- `pipeline/pyramid_consistency_err`: for every page and its four children, |area-weighted mean of children - parent| <= one quantization step, over all pages written.
- Border samples equal the neighbour's samples bit for bit, including across a page boundary inside the lidar area (a face edge test can use synthetic data).
- Quantization: max |h_decoded - h_normalized| <= scale/2 and scale <= source sigma / 4 on every page (report the worst page).
- Report `pipeline/bytes_per_km2` per level for u16 + zstd, compared with S4's LERC numbers (1.06 MB/km^2 at 1 m, 1 cm max error).
- Rebuild from scratch gives identical page hashes (`pipeline/build_reproducible`). No em-dashes.
