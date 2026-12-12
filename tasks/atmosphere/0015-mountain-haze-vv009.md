---
id: atmosphere-0015
layer: atmosphere
title: "Valley mountains: haze (aerial perspective) at 12 to 25 km against photos vv009 and vv001"
status: claimed
owner: claude-agent-haze1
branch: atmosphere/0015-mountain-haze-vv009
claimed_at: 2026-12-12
depends: [valley-view-0004]
metric: bench/mountains vv009 and vv001 mountain-region C*, b* and Y ratios (render / photo) toward 1
---

## Goal

The biggest gap in the Valley View mountains scorecard (docs/goals/valley-mountains-vv009.md): photo vv009's Twin Peaks / Broads Fork face at 17 km is a blue veil (mountain-region C* 26, b* -25); the live engine's is tan (C* 7, b* -5) and 20 to 36% darker. Diagnose before tuning and give each cause's share of the gap:

1. Camera: auto white balance under `--stand`, exposure.
2. Aerial perspective as applied in the engine at 5 to 25 km vs the offline model.
3. Aerosol amount: Natural Present (ADR 0004, clean summer AOD 0.050) vs the photo days.

Then fix what is engine error, inside `atmosphere` or `camera-optics`, behind the scorecard. The owner view (stand 40.701214,-111.858794,156; utc 2012-06-25T21:00) must not get worse; `orbit_shots_check` stays 6/6; atmosphere budget kept. Photo-day aerosol, if it is the cause, is a scoring-time observation condition (ADR note), not a new default.

## Acceptance

Each cause measured with numbers; every attempt in `layers/atmosphere/experiments.jsonl`; before/after side-by-sides in the gallery; README log entry; journal.
