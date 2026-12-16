---
id: materials-0006
layer: materials
title: Lithology functions (quartzite, shale, siltstone; rind, stains, banding) measured against talus photos
status: open
owner:
branch:
claimed_at:
depends: [materials-0005]
metric: materials/luma_cv at 1 m and 0.3 m vs the held-out talus photos
---

## Goal

Per-lithology material functions: grain contrast, bedding bands in shale and siltstone, a darker weathering rind on exposed faces with lighter fresh fractures, iron-oxide stains. Amplitudes are measured, not guessed: per-block luma coefficient of variation and colour spread on the S10 talus photos (`bench/references/ground-manifest.json`, evaluation only), with the method written in the README.

## Acceptance

- `materials/luma_cv` at 1 m and 0.3 m inside the photos' interquartile range.
- Mean albedo per lithology unchanged within 1% (rule 4).
- Cost inside the layer's budget line.
