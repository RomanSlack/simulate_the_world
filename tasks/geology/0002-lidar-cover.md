---
id: geology-0002
layer: geology
title: Measured lidar cover and class 1 rock fraction (ADR 0025 decision 7)
status: claimed
owner: claude-agent-rock1
branch: geology/0002-lidar-cover
claimed_at: 2026-12-12
depends: [geology-0001, data-pipeline-0011]
metric: class 1 f against lidar bare (rms per cell); vv014 face crown fraction against the photo
---

## Goal

Where 3DEP lidar measured a rock cell, take its rock fraction and its tree cover from the lidar instead of satellite unmixing:
- class 1 f = the lidar bare share;
- the stand's cover = the lidar tree cover, carried to the GPU in `geology.rock`.w.

## Context

- Single-window calibrations of the class 1 f failed on an independent window (bias -0.03 to +0.18; `layers/geology/experiments.jsonl`, 2026-12-12).
- forest1's data-pipeline-0011 measured 20,540 rock cells around Olympus (12,680 valid). On class 1, SMA f is 0.417 against lidar bare 0.601, with a per-cell rms of 0.275.

## Acceptance criteria

- build_rock writes `C.cover` (u8 per cell per page with a measured cell, coarser levels where all four children are measured) and sets class 1 f = bare where measured.
- `geology.rock`.w encodes the cover. `rock_unmix` decodes `cover_measured` and `cover`, and tests validity as w > 0.
- Lead's gates: no visible seam at the lidar edge (vv014 plus an oblique), measured cost, default view unchanged without `--rock`.
- Clippy clean, geology tests pass, orbit_shots_check passes.
