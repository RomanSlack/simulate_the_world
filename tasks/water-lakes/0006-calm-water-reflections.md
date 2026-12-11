---
id: water-lakes-0006
layer: water-lakes
title: "Calm-water reflections of terrain: contract request to lighting-gi and a measured prototype"
status: claimed
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [water-lakes-0001, render-core-0002]
metric: lakes.reflection_flip
---

## Goal

Calm lakes and tarns mirror the mountains, and screen-space reflection fails exactly there (the mirrored ridgeline is above the screen). Propose and prototype `reflect_radiance(pos, dir, roughness)`: screen-space reflection for near content plus a low-resolution horizon panorama (terrain and sky around the water level, refreshed over several frames) as fallback.

## Acceptance criteria

- Written contract request to `lighting-gi` (in its task folder or an ADR if `lighting-gi` is still M0), including who owns the cost line.
- `bench/scenes/lakes/tarn-calm`: a calm tarn in a cirque from the shore and from 1 km, reference rendered in Mitsuba 3 with identical geometry; `lakes.reflection_flip` <= 0.10 (provisional) for the prototype, with SSR-only and panorama-only ablations reported.
- GPU cost of each variant under `tools/gpu-lock`, with clocks verified.
- Gallery images of the comparisons in `gallery/YYYY-MM-DD/`. No em-dashes.
