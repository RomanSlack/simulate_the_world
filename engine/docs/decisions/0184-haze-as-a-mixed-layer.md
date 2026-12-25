# ADR 0184: Haze as a layer with a day and a season

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `atmosphere` (density table, `AtmosphereParams::mixed_layer`), `apps/stw` (one call per frame)
**Depends on:** ADR 0301 (haze stirred to 3 km), which stays the default. The layer is off unless `STW_HAZE_LAYER` is set

## Context

The clear-air model holds one aerosol profile for every hour and month: OPAC continental clean, 1 km nodes, flat to 1 km and falling by e per km to 3 km. Real haze is stirred from the ground up. In June the stirred layer over the Salt Lake Valley is about 190 m deep at dawn and 2,740 m at 14 h (MERRA-2 medians below), so visible range should change with hour and season.

The OPAC preset was also too hazy at the ground: 19.6 per Mm at AOD 0.050 where IMPROVE sites have a median of 10.5 (8.8 to 12.6). ADR 0301 fixes that with a static profile (10.7). This ADR is only about hour and season.

## Decision

`AtmosphereParams::mixed_layer: Option<MixedLayer>` replaces the profile's aerosol below the free air. The rules:

1. **Depth and humidity** by month and local solar hour come from MERRA-2 hourly data at 40.6 N 111.95 W (NASA POWER, 2010, 2015 and 2020, medians; PBLTOP through the hypsometric equation). The solar hour is the sun's hour angle, so there is no clock or place setting. The day's layer reaches one height over valley and slopes, so over the 1,300 m floor it is 445 m deeper than over the 1,745 m reanalysis cell.
2. **After sunset** the day's layer stays aloft with its haze. The shallow night layer gains only what the ground gives off since the layer was deepest, as an excess (top / depth - 1) that is zero at that hour, so nothing jumps.
3. **Humid air swells haze**: IMPROVE f(RH), small ammonium sulfate (Pitchford et al. 2007), on 35% of the dry extinction. A stirred layer holds one mixing ratio of water, so its humidity climbs to its top. That makes the denser band under the clean air without a parameter for it.
4. **The column is kept.** Every hour has the preset's AOD to 1e-4, so orbit keeps its air.
5. The density table gets 62.5 m nodes below 8 km (256 nodes, was 128 at 1 km). The aerial transmittance march is exact for any node layout.
6. The state is rounded (1% of the depth, 0.25% humidity), so a running clock rebuilds the tables in small steps. The cost of a rebuild under a fast clock is not measured.

**Assumed, not measured:** the 35% swelling share, half of the sources at the ground, a 5 day lifetime, a layer edge of a tenth of its depth, at least 120 m of night layer. The first three set how strong dawn haze is.

Phase function and absorption stay OPAC's: `scout-skylight` compared the measured NEON_ONAQ summer aerosol with it at equal AOD and found sky luminance within 0.3% and colour within 2%.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| All haze in the shallow layer at dawn | The day's haze does not sink at night. It would need a source that natural air lacks |
| Slow horizontal cells of haze | Not built. Needs measured variation at 5 to 20 km before it earns a cost per pixel |
| Shadows of ridges and clouds in the haze | `goldenhour` has them (`shafts.slang`) |
| A static deeper profile (ADR 0301) | It is the default. No hour or season, and so far the eye does not miss them |

## Results (2026-12-25)

**Where the blue comes from** (vv014, `bench/haze.sh split`, OPAC profile, fixed exposure, linear light): in front of oak brush at 2.1 km the air gives 66% of the blue, 82% in the darkest quarter; in front of shaded conifers at 2.8 km 81% and 97%. Without air b/g of the brush is 0.36, with air 0.75, in the photo 0.64. So the cast is light of the air and not of the leaves. Less aerosol removes about half of the excess in lit brush and about a tenth in the darkest quarter: gas scattering gives the rest, so no haze profile can finish the job there.

**Contrast by distance** (p95/p5 of linear luminance in three equal shares of the mountain, RTX PRO 4500 pod, before the fix of the 18 h step). "Stirred" and "layer" use an AOD that gives the measured ground haze (vv014 0.056, vv001 0.173, vv009 0.112), "old" the views file's:

| View | km | photo | old | stirred (0301) | layer (0184) |
|---|---|---|---|---|---|
| vv014 | 2.4 | 3.86 | 3.49 | 4.12 | 4.22 |
| | 2.7 | 9.40 | 7.47 | 9.77 | 10.09 |
| | 3.1 | 9.14 | 6.87 | 8.39 | 8.56 |
| vv001 | 12.8 | 1.79 | 1.50 | 1.52 | 1.57 |
| | 14.1 | 1.69 | 1.73 | 1.75 | 1.82 |
| | 15.3 | 1.91 | 1.83 | 1.88 | 1.95 |
| vv009 | 11.1 | 1.56 | 1.92 | 1.99 | 2.05 |
| | 13.7 | 1.82 | 1.78 | 1.86 | 1.92 |
| | 16.5 | 1.72 | 1.65 | 1.70 | 1.74 |

**Blind verdicts:**

| Pair | View | Verdict |
|---|---|---|
| layer against old | vv014 | layer, small |
| | vv009 | layer, very narrow (the photo's veil is a lens or window, `scout-haze`) |
| | vv001 | **old**: same mountains, but AOD 0.173 greys the sky |
| | low sun, dawn valley (first version) | layer, small both times |
| layer against stirred | vv014, low sun, dawn valley | **tie, three times** |

So nearly all of the visible gain is ADR 0301's. In the dawn valley the layer adds 2 to 4 of 255 at the foot of the slopes and takes 1 to 3 at the crests: the right sign, about a fifth of what an eye notices. That is why it stays a switch.

**Views file unchanged.** Ground haze of a photo day cannot be set through the column: at vv001 the column that gives the measured 37 per Mm greys the sky and lost. A hazy day near the city needs more haze low down at the same column.

## Open

- **Not run, not compiled** after the last change (rule 2, finer rounding, merge with ADR 0301's final state): tests, clippy, any picture. `ROUND=N bench/haze_check.sh` runs all of it. One commit earlier `cpu`, `distance`, `gpu`, `orbit` and `sky` passed; the skyline test read 2.30% (limit 2.5% since ADR 0301); `irradiance` crashed once without the GPU lock and passed twice with it.
- The finer table is on for every picture and has not been compared picture against picture with the old one.
- Orbit view and winter with the layer have not been looked at.
- Climate and solar hour are Salt Lake's wherever the camera is. Wrong month in the southern hemisphere. Needs a fade to the preset with distance before it can be a default.
- `weather` has a winter haze of its own. Only one of them may own January.
- No haze seen lying in the valley. `scout-haze` found no measured inversion without a city, so the layer was not made stronger to please the eye.

## Consequences

Visible range depends on hour and month at the same column. Climate values are Salt Lake's everywhere, as the ground altitude of the model already is. The monthly column of `season-spring` (`seasonal_aod550`) multiplies with this.

## How we would know we were wrong

Ground extinction outside the IMPROVE range for the same column (test `ground_haze_as_measured`), a column that changes with the hour (`every_hour_keeps_the_column`), or blind verdicts that prefer the static profile. A tie, as now, means it has not earned its place as a default.

## Sources

- NASA POWER hourly API (MERRA-2): PBLTOP, PS, T2M, RH2M.
- IMPROVE f(RH) table: <https://vista.cira.colostate.edu/Improve/the-improve-algorithm>, `fRHRevisedIMPROVE.csv`.
- IMPROVE against AERONET NEON_ONAQ: `air-distance`, note of 2026-12-25.
