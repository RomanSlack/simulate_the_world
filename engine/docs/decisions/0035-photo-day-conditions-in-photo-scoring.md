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

## Amendment 1: exposure-matched luminance (Accepted 2026-12-12 by the lead under owner delegation; drafted by forest1 from geology-0008)

**Context.** geology-0008 decomposed vv009's bright-rock gap (Y p95 ratio 0.69). On the photo's own sky in a 60 px band just above the scored ridge, where the DEM sees no terrain either, the render is 0.73 to 0.75 of the photo. haze1 measured the same 0.73 (atmosphere-0015). Every pixel scales with it: the engine meters its frame (vv009: tan grass), the photo's camera meters its own. About 79% of vv009's ln p95 gap is that exposure; at matched exposure vv009 reads p5 / p50 / p95 0.91 / 1.07 / 0.95. Sunlit-slope shading explains about none of it (`layers/geology/tools/slab_gap.py`, `layers/geology/experiments.jsonl`). Climbing rock albedo against the unmatched ratio would have raised the granite end member about 1.4x for an exposure difference.

**Decision.** The scorecard reports `exposure_sky_ratio` (render / photo median luminance in that sky band) and its headline Y p5 / p50 / p95 ratios are divided by it. The as-rendered ratios are always printed beside them. Contrast scores (p95/p5, std/mean) do not depend on it. A photo's exposure is treated like its white balance (decision 2): a property of the photo's camera, not a target for the engine's scene.

**Guard (what this assumes).** Matching on the sky band assumes the engine's sky radiance near the horizon is right. atmosphere-0015 supports this: mountain-to-sky ratios match within 3% in green on vv009 and within 5% (R, G) and 9% (B) on vv001. Where the engine's sky is wrong, exposure matching would move the error onto the mountains. So the as-rendered ratio stays in every report, and a band ratio far from 1 is flagged in the review. The band has to hold at least 500 photo sky pixels (wires and clouds out); otherwise the ratio is not computed and the headline stays as rendered.

**How we would know it is wrong.** The band ratio disagrees with an independent exposure reference by more than about 5%: the neutral boxes' absolute luminance against the engine's at the same objects, once render-core-0014 or a photo-matched near field makes that possible. Or the mountain-to-sky ratios drift apart while the matched ratios look fine.
