---
id: terrain-micro-0009
layer: terrain-micro
title: Replace flat yellow-green lichen blobs with crustose lichen texture (rule 9)
status: open
owner:
branch:
claimed_at:
depends: []
metric: rule 9 visual check at frames 4700 and 5300; per-face crop variance vs photos
---

## Goal
`ground.rs grain_albedo` and the shader paint half the lichen-covered grains a flat [0.30, 0.33, 0.10] behind a smooth noise mask: flat colour, a rule 9 failure (gallery 981 rows 1 and 4).

## Acceptance
- Crustose lichen as procedural texture in both twins: areolae, dark prothallus boundary lines, albedo variance and roughness, prefiltered by footprint, colours from measured lichen spectra (cite source).
- Cover from a measured or cited lichen-cover range on Wasatch quartzite; mean colour kept per block.
- Single-block crop variance within the photo range.
