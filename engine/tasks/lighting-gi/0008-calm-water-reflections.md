---
id: lighting-gi-0008
layer: lighting-gi
title: "reflect_radiance for calm water: screen-space reflection plus horizon panorama fallback"
status: open
owner:
branch:
claimed_at:
depends: [lighting-gi-0002, lighting-gi-0006, water-lakes-0006]
metric: lakes.reflection_flip
---

## Goal

Answer the request in water-lakes-0006, which the lighting-gi spec accepts, with `reflect_radiance(pixel, dir, roughness)`. It tries, in order:
1. screen-space reflection of the current opaque frame;
2. a low-resolution panorama of terrain and sky around the water level, with terrain silhouettes from the horizon pages;
3. `light.env`.

The cost goes in `lighting.reflect` (0.25 ms, only when water pixels exist).

## Context

Spec Outputs (`light.reflection`), Budgets. SSR fails exactly where calm tarns need it: the mirrored ridgeline is above the top of the screen. No history is needed, because the pass runs after opaque material resolve and before `water.surface`.

## Acceptance criteria

- `bench/scenes/lakes/tarn-calm` from the shore and from 1 km: `lakes.reflection_flip` <= 0.10 (provisional) against the Mitsuba reference from water-lakes-0006. Report SSR-only and panorama-only ablations.
- `pass.lighting.reflect` p99 <= 0.25 ms with a tarn filling 30% of the screen, through `tools/gpu-lock` with clocks recorded. 0 ms (pass skipped) when no water pixel is visible.
- Gallery comparison images.
- No em-dashes.
