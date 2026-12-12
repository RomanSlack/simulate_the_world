---
id: trees-conifer-0031
layer: trees-conifer
title: Canopy gap sky view from lidar vs the stand's shadowed ground (vv014 dark end)
status: claimed
owner: claude-agent-forest1
branch: trees-conifer/0031-gap-sky-view
claimed_at: 2026-12-12
depends: []
metric: valley/vv014_Y_p5_ratio_exposure_matched
---

## Goal

The vv014 region's p5 is 1.5x the photo's (exposure-matched, ADR 0035 amendment 1). Lead
hypothesis: the stand's shadowed gaps get too much sky. Measure the gap sky view from lidar
canopy geometry by cover class, compare it with the stand's dg, fix the sky term if that is
the gap. Then crown albedo against a sourced conifer canopy reflectance.

## Result (2026-12-12)

- Measured (`layers/trees-conifer/tools/gap_sky_view.py`): sky view of the gap floor
  1 / (1 + 1.5 la); the stand's dg is within about 10% up to cover 0.35 and too low above.
  Hypothesis refuted.
- Arms (lidar dg, crown-based gap fill, both): inert on vv014 and the owner view; reverted.
- The dark end is near-band path radiance and the photo's tone curve: in the 0-3 km band
  the engine's path radiance alone equals the photo's p5. Numbers in experiments.jsonl.

## Next (lead, 2026-12-12)

1. Photo side: score.py's sRGB linearisation vs the vv014 camera's real response; how much p5 moves.
2. Near-band haze: engine path radiance at 0-3 km vs the photo's darkest shadowed pixels at known
   distances (dark-object test); vv014's photo-day aerosol (MERRA-2 via NASA POWER). Shares before
   any engine change.
3. Crown albedo against a sourced visible-band conifer canopy reflectance.
