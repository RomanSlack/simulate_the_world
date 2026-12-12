---
id: geology-0003
layer: geology
title: Rest mosaic of rock cells and the lidar shrub share (ADR 0025 decision 8)
status: claimed
owner: claude-agent-rock1
branch: geology/0003-rest-mosaic
claimed_at: 2026-12-12
depends: [geology-0002]
metric: rule 9 on the rest of rock cells (no flat rest); vv014 face-band Lab of lit vegetated pixels against the photo; geology.rock cost
---

## Goal

The rest of a rock cell (the ground that is not bare rock) is drawn as one flat measured colour per footprint. Give it measured structure (shrub, cured grass and soil patches) whose area mean stays the measured rest colour (rule 4).

## Context

Lead's decision 2026-12-12: do it with decision 8 as sketched, measure the cost first (about 0.01 ms of headroom), and if it does not fit, put the pattern on the materials-0008 page-bake path. "Browner" was measured first and is not supported: the face rest is 8 L* too bright and twice too green, and no mean was moved (`experiments.jsonl`, `rest-colour-vs-photo`).

## Acceptance criteria

- Field v19: `C.cover` u16 (tree code, shrub share of the ground), loader and decode test. Done.
- Mosaic mean within 1% of 1 per channel (CPU twin). Done (0.1%).
- On the live line only if it fits the `geology.rock` line and has no straight or flat patch edges at any distance. Not met by the in-pass prototype (+0.016 ms, straight lattice edges near), so it stays behind `STW_REST=1` and the pattern moves to materials-0008.
- Default view unchanged without `STW_REST`; clippy, tests and orbit_shots_check pass.
