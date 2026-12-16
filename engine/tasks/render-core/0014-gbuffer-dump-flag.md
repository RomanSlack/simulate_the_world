---
id: render-core-0014
layer: render-core
title: G-buffer dump flag for headless shots (depth, normal, albedo, material id), off by default
status: open
owner:
branch:
claimed_at:
depends: []
metric: refs/pairs completeness (bench/mountains pairs.py "missing" list empty)
---

## Goal

`apps/stw --headless --shots ... --gbuffer` writes, next to each `shot-NNNNN.ppm`, the engine's own per-pixel buffers for the same frame: linear view depth in metres (float32 `.npy` or 32-bit EXR), world-space (ENU at the camera) unit normal, base albedo (linear, before lighting), and a material / layer id (u8: terrain, rock, stand, tree, grass, shrub, snow, water, sky). Off by default; no cost when off.

## Context

valley-view-0004 saves photo/render pairs for the realism dataset (ai-0004, docs/research/09) under `$STW_DATA/refs/pairs/<view>/`. Today `pairs.py` stands in with DEM ray-cast depth and DEM normals plus debug renders (`--debug-levels`, `--rock-debug`, `--no-albedo`, ...); `pair.json` records "no engine G-buffer dump". DEM depth disagrees with the engine wherever trees, rock relief or the pages' LOD differ, and albedo can only be guessed from `--no-albedo`.

## Acceptance

- Flag off: frame time and output bit-identical to main (bench quick, L40S).
- Flag on: four files per shot, same size as the shot; depth agrees with `bench/mountains/dist.py` DEM depth within 2% on bare terrain at vv009; normal and albedo visually checked on vv014 (gallery).
- `bench/mountains/render.sh` passes `--gbuffer` when `PAIRS=1`, and `pairs.py` copies the buffers and drops the "missing" note.

## Notes

Read back from the existing G-buffer targets after the frame; copy to staging once per shot only (headless shots are not timed per frame). Filed by forest1 at the lead's request (2026-12-12).
