---
id: terrain-0020
layer: terrain
title: Fast spin in the live path - no near-eye collapse, no fallback tile above the eye
status: claimed
owner: claude-agent-terrain5
branch: terrain/0020-spin-fallback
claimed_at: 2026-12-11
depends: [terrain-0019]
metric: spin.txt replay (valley-view-0002) - frames with more than 1,000 missing near the eye; frames with a fallback surface above the eye ("brown sky")
---

## Goal

After terrain-0019 the live path still collapses in a 240 deg/s spin (valley-view-0002's `apps/stw/scripts/spin.txt`): drawn clusters 43,870 to 17, missing 55k, request overflow, 0.7 s to recover. A coarse fallback tile whose surface lies above the 1,311 m floor is drawn near the camera: its underside reads as a murky brown ceiling, its skirts as walls (gallery/live/1038, clip 1036). Also at startup.

1. Find why the live path collapses despite LRU eviction and the generation cap.
2. Keep a view-independent ring of fine nodes resident around the eye, so a turn never falls back near the camera.
3. Never draw a fallback whose surface lies above the eye (clamp or skip it, rule 4).

## Acceptance

- spin.txt replay: no frame with more than 1,000 missing near the eye; no brown-sky frames (checked on the recorded frames).
- Dive determinism and crack bench unchanged; standpoint and valley-walk counters no worse than terrain-0019.
