---
id: valley-view-0005
layer: valley-view
title: Lush summer alpine basin from the air (Albion Basin / Cecret Lake, upper Wasatch) matches July photos
status: claimed
owner: claude-agent-alpine1
branch: valley-view/0005-alpine-basin
claimed_at: 2026-12-12
depends: [terrain-0018, valley-view-0004]
metric: valley-view/alpine_basin (bench/alpine: exposure-matched luminance, contrast, chroma, class layout forest/meadow/talus/cliff/water/snow per photo)
---

## Goal

Owner request (2026-12-12): a lush summer alpine scene seen from the air, in the spirit of the procedural film github.com/Leonxlnx/watershed (docs/03-basin.jpg: a peak, a turquoise lake, conifer forest and meadows, low side light). Real-world equivalent inside our data: the upper Wasatch. Phase 1 picks the basin with the best open-licence July to August photos (Albion Basin and Cecret Lake under Sugarloaf and Devils Castle, or Lake Blanche under Sundial). Phase 2 is the High Uintas (data plan only until phase 1 works).

## Method (as bench/mountains)

1. 5 to 10 evaluation-only reference photos (CC or public domain, July to August), manifest with licence and author, images under `$STW_DATA/refs/alpine/` (never in git); pose resected from the 5 m lidar DEM; photo-day conditions (ADR 0035).
2. Matched live-engine renders (`apps/stw --headless --stand`, `--warm 400`), exposure-matched scores, ranked gaps: forest density and clumping, meadow / forest / talus / cliff layout, lake colour, summer snowfields, rock structure and contrast, shadows.
3. Climb the biggest gap one measured change at a time; changes in other agents' layers go through the lead.

## Acceptance

- Phase 1: views in `bench/alpine/views.json` with solved poses (overlay checked by eye), a one-command scorecard, first matched renders in the gallery with honest captions, ranked gaps reported to the lead.
- Phase 2: a short data plan for the High Uintas (3DEP lidar coverage, NAIP, LANDFIRE, lakes) in `docs/goals/`.

## Notes

- 2026-12-12 (alpine1): phase 1 scorecard in place (`bench/alpine/run.sh NAME VIEW...`), baseline and ranked gaps in [docs/goals/alpine-basin.md](../../docs/goals/alpine-basin.md), phase 2 data plan there too. The top three gaps sit in other layers (water-lakes, ecology/terrain albedo/grass, trees-conifer), so they go to the lead before any climb step. Flag-only experiments (`--grass`, `--clouds`) gave no honest gain (experiments.jsonl).
