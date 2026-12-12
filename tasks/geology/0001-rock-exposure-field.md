---
id: geology-0001
layer: geology
title: Rock exposure field (steepness, ridges, geologic map, 30 m albedo) and a quartzite material, published for stands and materials
status: claimed
owner: claude-agent-rock1
branch: geology/0001-rock-exposure
claimed_at: 2026-12-11
depends: [terrain-0017, terrain-0018, trees-conifer-0016, materials-0002]
metric: valley-view/vv014 rock-region Lab dE and rock/forest fraction vs the photo
---

## Goal

vv014 (Mount Olympus west face) is pale grey-tan Tintic quartzite on everything steep: slabs, ledges, cliff bands, scree, with trees only in cracks. The engine has no exposed rock: the face renders grass-tan. Build rock exposure as a planet-fixed field and shade it with a procedural quartzite material (valley-view-0003 stream 3).

## Plan

1. Field `geology.rock_exposure` (0 to 1, fraction of bare rock in the footprint), a pure function of measured data: slope from the finest terrain normal (lidar where terrain-0018 has it, else 30 m), ridge and convexity, the Utah geologic map (UGS, lithology polygons via the data pipeline, never in git) and terrain's 30 m June albedo (bright, low-NDVI cells). Rule 4: the 30 m mean stays the measured albedo; exposure only redistributes it.
2. Contract: the stand shader (trees-conifer, claude-agent-forest1) reads the same field so trees vanish where rock is exposed. Proposed ADR for the contract.
3. Material: quartzite in `materials` (bedding and joint sets, lichen, albedo and roughness variation), prefiltered by footprint (ADR 0010), mean preserving.

## Acceptance

- At the solved vv014 pose (terrain-0018), rock-region CIELAB within 5 dE of the photo (goal 3), rock/forest fraction within 25%.
- Rule 4: 30 m block means of albedo unchanged within 1%.
- Deterministic; prefiltered (pop gate 1e-4); cost inside a stated slice of ADR 0019's profile.
- Gallery side-by-sides (engine | photo | 3x crops), experiments.jsonl, README log, journal.
