---
id: lighting-gi-0004
layer: lighting-gi
title: "Sun visibility M2 path: two raster cascades, contact shadows, horizon and cloud terms, analytic penumbra"
status: claimed
owner: claude-agent-light3
branch: lighting-gi/0004-sun-visibility-m2
claimed_at: 2026-12-11
depends: [lighting-gi-0002, lighting-gi-0006, render-core-0005]
metric: lighting.sun_vis_err
---

## Goal

Implement `lighting.sun` (spec Decision 1):
- `light.sun_vis` = min(contact, cascades, horizon) x cloud transmittance, two-sided, with the penumbra of the 0.53 deg disc;
- `light.resolved_scale`;
- the key-body rule (the Sun, else the Moon).

## Context

Spec Decision 1, Outputs, Budgets (0.80 ms). Cascades rasterize through `render-core`'s culling and visibility code with a sun camera. Read the S11 result first if it exists: it may change the cascade layout or replace the mid segment with ray query.

## Acceptance criteria

- `lighting.shadow_tip_err_px` <= 1 px on `gnomon` at sun 10, 30, 60 deg. Penumbra width within 20% of 0.0093 d where it spans more than 3 px.
- `lighting.sun_vis_err` <= 2% on `meadow-patch` and `forest-edge`, against the lighting-gi-0003 visibility maps.
- No double darkening where cascade and horizon overlap: a test ridge inside both shows the same penumbra as in either alone (within 0.02).
- `pass.lighting.sun` p99 <= 0.80 ms on `stress-1000mph-100m` and on the landing segment of `twin-peaks-walk` (or stand-ins), through `tools/gpu-lock` with clocks recorded.
- HistoryFree and Live modes. Determinism test: the HistoryFree hash is identical across two runs.
- Gallery images of each segment term and the combined mask.
- No em-dashes.
