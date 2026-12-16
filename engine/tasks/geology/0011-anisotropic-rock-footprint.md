---
id: geology-0011
layer: geology
title: Anisotropic pixel footprint in the rock pass (grazing faces keep sub-cell detail)
status: open
owner:
branch:
claimed_at:
depends: [geology-0006]
metric: owner view twin finest band (1-2 px) toward vv001 0.064 with no shimmer (ADR 0010)
---

## Goal

`rock.slang` sizes its footprint as `dist * pix / max(cos_grazing, 0.25)`, the major axis. On grazing mountain faces this blends the 2.4 m masks to the cell's bilinear f too early, so the sub-cell pattern disappears. That cell-level f then shows as blotches and squares (see geology-0009).

## Numbers (geology-0006, L40S, owner view, temporary STW_ROCK_FP switch, reverted)

Twin finest band (1-2 px):

| Footprint | twin | lone |
|---|---|---|
| Major axis (current), v20 | 0.0605 | 0.030 |
| Major axis (current), v21 | 0.0618 | 0.030 |
| Minor axis (`dist * pix`), v20 | 0.0668 | 0.030 |
| Minor axis (`dist * pix`), v21 | 0.0691 | 0.030 |
| Geometric mean of the two, v21 | 0.0653 | 0.030 |

- Photo reference: vv001 0.064.
- The 2-16 px bands are unchanged within 0.001.
- Lone does not move, because its footprint is at least one cell either way.

## Plan

Filter along the mask's sampling axes (anisotropic filtering, or several taps along the major axis) instead of shrinking an isotropic footprint, which aliases.

## Acceptance

- Twin 1-2 px band between 0.060 and 0.066.
- No shimmer: a frame-to-frame difference check along a slow pan at twin and vv014, per ADR 0010.
- Rock pass cost within its budget slice (L40S p50 reported).
