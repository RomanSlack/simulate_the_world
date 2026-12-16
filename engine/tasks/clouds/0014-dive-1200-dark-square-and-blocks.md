---
id: clouds-0014
layer: clouds
title: Dive frame 1200 with --clouds - dark square (gallery 937) and rectangular blocks in the cloud deck (1095)
status: open
owner:
branch:
claimed_at:
depends: []
metric: orbit_shots_check plus visual
---

## Goal
Find and fix two artifacts seen at Dive frame 1200 (high orbit over Utah) with `--clouds`:
1. A small near-black square on the ground near the frame centre (gallery 2026-12-12/937, clouds agent's contact sheet). Not reproduced by the lead at 960x540 (gallery 1095), so it may depend on resolution, warm-up or timing.
2. Faint rectangular blocks in the cloud deck itself (visible in 1095, right half, upper centre).

## Acceptance
- Root cause stated for each, or the square shown to be non-reproducible across 3 resolutions and 3 warm-up counts.
- Frame 1200 with `--clouds` shows no rectilinear structure in the cloud deck at 960x540 and 1920x1080.
- orbit_shots_check passes; owner view unchanged.

## Notes
- Without `--clouds`, frame 1200 is clean at 960x540.
