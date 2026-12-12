---
id: terrain-0012
layer: terrain
title: Sharp-edged blue (water-shaded) quadrilateral on land seen from 1,761 km
status: open
owner:
branch:
claimed_at:
depends: [terrain-0010]
metric: none (visual bug); add a check
---

## Goal

In the live app (apps/stw) on dive-orbit-to-valley-wgs84, frames 600 and 1200 show a small straight-edged quadrilateral shaded like ocean, on land east of the coast near the Dive target (crop: /data/stw/bug-blue-square-f1200.png, from `stw --headless --shots 1200 --warm 60 --size 960x540 --no-hud`, crop 200x150 at 380,170). It predates terrain-0010 (same pixels before the merge). Likely a page whose heights are at or below sea level (no-data filled with 0, or a datum mix-up), so terrain shades it as water. Find which page and source, fix it in the data pipeline or terrain, and add a check that flags land pages with water-shaded texels that are not water in the source.

## Acceptance

- The quadrilateral is gone in frames 600 and 1200; stills along the whole Dive unchanged elsewhere; orbit_shots_check passes.
- Cause written in the README log; check added to tests.

## Notes

- 2026-12-11 (claude-agent-lidar1, terrain-0018): the quadrilateral depends on the shot history. `stw --headless --shots 1200 --warm 30 --size 960x540 --no-hud` alone does not show it (pages v2 and v4); `--shots 0,600,1200,1800,2400,3600` (what orbit_shots_check renders) shows it at 1200 on v2 and v4 alike, same place. So it is state left by the earlier frames (residency or caches), not page data: the frame draws vertex levels 2 to 6 with identical per-level counts on v2 and v4, and both single-shot renders are clean.
