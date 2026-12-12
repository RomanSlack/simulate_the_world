---
id: atmosphere-0015
layer: atmosphere
title: "Valley mountains: haze (aerial perspective) at 12 to 25 km against photos vv009 and vv001"
status: review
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

## Results (2026-12-12, claude-agent-haze1)

Diagnosis only: no engine error found, so no engine change (owner view and orbit stills untouched by construction; the only code change is `valley-bench --sun-el --targets`, CPU). Every attempt in `layers/atmosphere/experiments.jsonl`; README log; ADR 0035 (Proposed); gallery 1360, 1361. Renders: live engine on the L40S through `bench/mountains/render.sh`.

Share of the vv009 gap (render C* 7.0, b* -5.2; photo 25.8, -25.5):

| Cause | Measurement | Share |
|---|---|---|
| Engine auto white balance | `--wb d65`: C* 5.3, b* -1.4. AWB already pushes the range bluer | none (helps by 3.8 b*) |
| Engine aerial perspective | Implied surface albedo from DoRF-inverted mountain/sky ratios vs `valley-bench` is the same at AOD 0.05 and 0.30 (R, G within 15%); grey `--no-albedo` stand-in comes back grey (0.18, 0.19, 0.16) | none found |
| Aerosol amount | Photo hour: MERRA-2 0.07 to 0.08, ONAQ 0.067. `--aod 0.075`: C* 7.3, b* -6.0. Even 0.30: C* 8.7, b* -8.3 (greyer, not bluer) | about 2% of C*, 4% of b* |
| Exposure | Render sky at the same pixels 27% darker; mountain/sky in green within 3% of the photo | the whole Y gap (20 to 36%) |
| The photo's camera | Sunlit wall and gravel: red 0.76 of grey (cyan cast; vv001's camera is neutral); saturation 1.27 (vv003, same model). Removed from the photo: C* 25.8 to 18.8, near-horizon sky then matches the engine (20.4 vs 19.3) | about 37% of C*, 33% of b* |
| Unexplained | At the photo's aerosol the photo implies blue >= green > red surface reflectance (no rock or plant does that): more camera processing or a tinted train window (6 m eye fits as well as 1.7 m; cyan-lifted blacks) | about 60% |

vv001 (neutral camera): mountain/sky ratios in the 12 to 16 km bin within 5% (R, G) and 9% (B) at AOD 0.050; at the photo hour's 0.11 the scorecard moves C* 0.79 to 0.85, b* 0.83 to 0.93, Y 1.13 to 1.17.

Next (proposed, not done): ADR 0035 in `bench/mountains` (per-view `aod550` and neutral boxes; views.json is valley-view-0004's file); treat vv001 as the haze reference; vv009's colour as unreliable until the window question is settled; render surface colour (tan, implied albedo 0.09/0.10/0.07) is the materials and rock work already under way.
