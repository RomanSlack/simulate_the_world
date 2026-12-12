---
id: ocean-0005
layer: ocean
title: "water.surface pass at M2: the statistical ocean on the geoid inside The Dive"
status: claimed
owner: claude-agent-lakes
branch: water-lakes/0003-water-bodies-and-surface-pass
claimed_at: 2026-12-12
depends: [ocean-0002, ocean-0003, ocean-0004, render-core-0002]
metric: pass.water
---

## Goal

Ship the M2 ocean: water surface on the EGM2008 geoid (planet-shape GPU grid), ocean coverage blend at coarse bands, Cox-Munk glint oriented by the snapshot wind, sky reflection from the `atmosphere` and `clouds` sky views, upwelling from the chlorophyll pages, whitecap fraction (Monahan) x 0.22, sea-ice concentration blend, cloud shadow on the glint. One pass that will also shade lakes (body table, row 0 = ocean).

## Context

Ocean spec, Representation (B0-B1) and Budgets. Needs the water-cluster and `vis.depth_solid` requests answered by `terrain` and `render-core` (ocean Open question 2). If they are not available yet, a per-pixel analytic ellipsoid-plus-geoid intersection is an acceptable M2 stand-in at B0-B1 (no waves exist there); document it as such.

## Acceptance criteria

- Runs inside `dive-orbit-to-grass`; images of the orbital start with glint copied to `gallery/YYYY-MM-DD/` with captions.
- `pass.water` p99 <= 0.4 ms on `dive-orbit-to-grass` under `tools/gpu-lock`, with clocks verified per the bench rules; combined with material resolve within 1.5 ms once that line exists.
- Determinism: hash of the CPU reference of the shading inputs (state, chlorophyll, coverage) stable across runs and thread counts.
- LAYERS.md row moves to M2 only when the whole Dive runs within the frame budget. No em-dashes.
