---
id: ocean-0009
layer: ocean
title: "Ocean body (row 0) in the shared water.surface pass: geoid surface, orbital glint, chlorophyll"
status: open
owner:
branch:
claimed_at:
depends: [ocean-0005, ocean-0002, ocean-0003, ocean-0004]
metric: pass.water
---

## Goal

Add the ocean to the `water.surface` pass that water-lakes-0003 / ocean-0005 put in `apps/stw` (`layers/water-lakes/src/pass.rs`, `shaders/lakes.slang`): body row 0 with the surface on the EGM2008 geoid (planet-shape GPU grid), ocean coverage blend at coarse bands, Cox-Munk glint oriented by the snapshot wind, sky reflection from the atmosphere consumer set, upwelling from the chlorophyll pages, whitecap fraction (Monahan) x 0.22, sea-ice concentration blend. This replaces terrain's below-geoid stand-in from orbit.

## Context

Split from ocean-0005 on 2026-12-12 (the lakes part is done there). The pass already reads `vis.depth`, `light.sun_vis` and the atmosphere consumer set, and shades with `water_surface.slang`. Where the ocean code lives (in the shared crate or a new ocean module the pass calls) is part of this task; keep one full-screen draw.

## Acceptance criteria

- Ocean visible with sun glint at the Dive's orbital start (frames 0 to 1200); stills from the live engine, A/B with `--no-lakes`/ocean off, in `gallery/YYYY-MM-DD/`.
- `pass.water` p99 <= 0.4 ms for lakes and ocean together on the Dive under exclusive `tools/gpu-lock`, clocks verified.
- `orbit_shots_check.py` passes (the ocean changes the exposure of orbital frames).
- Determinism: hash of the CPU reference of the shading inputs (state, chlorophyll, coverage) stable across runs and thread counts.
