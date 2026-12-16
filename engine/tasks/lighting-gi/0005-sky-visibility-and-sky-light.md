---
id: lighting-gi-0005
layer: lighting-gi
title: "Sky light: GTAO merged with horizon pages, bent cone, terrain bounce, prefiltered environment"
status: open
owner:
branch:
claimed_at:
depends: [lighting-gi-0002, lighting-gi-0006, atmosphere-0007]
metric: lighting.irradiance_err (shadowed pixels)
---

## Goal

Implement `lighting.sky` and `lighting.env` (spec Decision 2). Sky visibility is one cosine-weighted horizon integral with h(phi) = max(h_screen, h_far). Outputs:
- `light.sky_vis`: visibility, bent normal, specular cone;
- `sky_irradiance(pixel, n)`: sky SH9 over the visible cone, plus terrain bounce for the occluded directions;
- `light.env`: the GGX-prefiltered environment.

## Context

Spec Decision 2 and 3, Outputs, Budgets (`lighting.sky` 0.30 ms, `lighting.env` 0.05 ms). GTAO reference implementation: XeGTAO (MIT). Irradiance in shadowed pixels is where this matters most: the shadow-to-sun ratio is about 0.10 on clear days.

## Acceptance criteria

- `lighting.irradiance_err` on shadowed receivers <= 15% in `meadow-patch` and `cirque` (with and without snowfield), against lighting-gi-0003. Also report the error with the bounce term off, to show what the term buys.
- Near/far agreement: a ridge at the GTAO radius boundary gives continuous sky visibility (step <= 0.02) as the camera moves through the boundary.
- `sky_irradiance(pixel, -n)`, used by a two-sided test leaf, matches Mitsuba's back-face irradiance within 15%.
- `pass.lighting.sky` + `pass.lighting.env` p99 <= 0.35 ms, through `tools/gpu-lock` with clocks recorded.
- HistoryFree equivalent implemented (16 slices x 32 steps, no temporal reuse).
- Gallery images.
- No em-dashes.
