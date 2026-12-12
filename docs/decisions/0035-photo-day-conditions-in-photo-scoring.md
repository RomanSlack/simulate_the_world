# ADR 0035: Photo-day observation conditions in photo-matched scoring

**Status:** Accepted (2026-12-12, lead under owner delegation: scoring-only, defaults unchanged)
**Date:** 2026-12-12
**Affects:** `bench/mountains` (scorecard), `atmosphere` (aerosol amount at scoring time only), `camera-optics` (photo camera colour), ADR 0004 and ADR 0021 (unchanged defaults)

## Context

The Valley View mountain scorecard (docs/goals/valley-mountains-vv009.md) compares the live engine with modern photos at their solved pose and time. The time of day is already matched (`--utc`). Two other conditions of the photo day are not:

1. **Aerosol.** The engine renders the Natural Present clean-summer air (AOD 0.050 at 550 nm, ADR 0021; ADR 0004 excludes urban pollution). The photo days were hazier. MERRA-2 (NASA POWER, hourly AOD 550 nm at the photo spot) and AERONET NEON_ONAQ (daily level 2.0, 70 km west):

   | View | Photo time (UTC) | MERRA-2 at the photo hour | ONAQ daily |
   |---|---|---|---|
   | vv009 | 2016-07-06 20:36 | 0.07 (20 h), 0.08 (21 h) | 0.067 |
   | vv001 | 2015-07-05 23:21 | 0.12 (21 h), 0.10 (23 h) | 0.045 (the morning after 4 July was 0.37 to 0.40) |

2. **The photo's own camera colour.** vv009's sunlit concrete wall and ballast gravel decode to linear g/r 1.31, b/r 1.35 (a cyan cast, red at 0.76 of a grey-card balance), and its sky is 1.49x bluer in b/r than the engine's at the same pixels; vv001's camera keeps gravel and concrete near neutral (g/r 0.95 to 1.01, b/r 0.84 to 0.90). The engine white-balances to the light at the camera (ADR 0023), the ideal grey card. A photo's AWB is the camera maker's and differs per photo.

atmosphere-0015 measured what each costs on vv009 (render / photo, mountain region): see the task file and `layers/atmosphere/experiments.jsonl`. In short: on vv009 the photo-day aerosol moves C* 7.0 to 7.3 (photo 25.8) and the photo's camera colour accounts for about 7 of the 19 C* units; on vv001 (neutral camera) the photo-hour aerosol moves the C* ratio 0.79 to 0.85 and b* 0.83 to 0.93; aerial perspective in the engine follows its physics (no engine error found).

## Decision

1. Photo-matched scoring renders at the **photo day's aerosol**: each scored view in `bench/mountains/views.json` gets an `aod550` (MERRA-2 at the photo hour, AERONET ONAQ as the cross-check), passed as `--aod`. The defaults stay as they are: Natural Present clean summer (0.050) for `--stand`, the Natural Present preset for the Dive.
2. Each scored photo gets **neutral references**: boxes on sunlit grey objects (concrete, ballast) in `views.json`. The scorer reports the photo's cast from them and scores the photo both as shot and white-balanced on them; the white-balanced score is the one the engine climbs.
3. Neither condition is fitted to the mountains: the aerosol comes from measurements, the cast from objects that are not scored.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Raise the default aerosol until the mountains look like the photos | Breaks ADR 0004 and 0021 (no urban aerosol in the Natural Present), and does not work: AOD 0.30 (4x the photo day) gives C* 8.7, b* -8.3 against the photo's 25.8, -25.5 (more aerosol greys the range) |
| Emulate the photo camera's AWB in the engine (grey world on image statistics) | One camera per photo; ADR 0023 chose the grey-card balance on purpose. A camera-population model belongs in camera-optics, not in the score |
| Score only chroma ratios between mountain and sky (WB-invariant) | Useful as a diagnostic (used by atmosphere-0015); it is blind to a sky that is itself wrong |

## Consequences

- `views.json` gains `aod550` and `neutral` per view (owned by valley-view-0004; forest1 or the lead applies it).
- Scores from before this change are not comparable to scores after it for vv009 (cast 0.76 in red) and vv001 (AOD 0.11 instead of 0.050).
- Photos without a sunlit neutral object can only be scored with the WB-invariant ratios.

## How we would know we were wrong

- Several photos with neutral cameras still show bluer, more veiled mountains than the engine at their measured photo-day aerosol: then the engine's aerial perspective or the aerosol profile (mixing height, near-ground share of the column) is wrong, not the photos.
- The neutral references disagree with each other in one photo by more than about 5% in g/r or b/r.
