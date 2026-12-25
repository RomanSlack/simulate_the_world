# ADR 0184: Haze as a layer with a day and a season

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `atmosphere` (density table, `AtmosphereParams::mixed_layer`), `apps/stw` (one call per frame)

## Context

The clear-air model holds one aerosol profile for every hour and month: OPAC continental clean, 1 km nodes, flat to 1 km and falling by e per km to 3 km. Real haze is stirred from the ground up. In June the stirred layer over the Salt Lake Valley is about 190 m deep at dawn and 2,740 m at 14 h (MERRA-2 medians below), so visible range should change with hour and season.

The preset is also too hazy at the ground. The `air-distance` lane compared IMPROVE stations in the dry interior West with the column at AERONET NEON_ONAQ: on June and July days with AOD 0.04 to 0.06 the ground extinction has a site median of 10.5 per Mm at 550 nm (sites 8.8 to 12.6). The engine has 19.6 per Mm for AOD 0.050.

## Decision

`AtmosphereParams::mixed_layer: Option<MixedLayer>` replaces the profile's aerosol below the free air. The rules:

1. **Depth and humidity** by month and local solar hour come from MERRA-2 hourly data at 40.6 N 111.95 W (NASA POWER, 2010, 2015 and 2020, medians; PBLTOP through the hypsometric equation). The solar hour is the sun's hour angle, so there is no clock or place setting. The day's layer reaches one height over valley and slopes, so over the 1,300 m floor it is 445 m deeper than over the 1,745 m reanalysis cell.
2. **After sunset** the day's layer stays aloft with its haze. The shallow night layer gains only what the ground gives off since evening.
3. **Humid air swells haze**: IMPROVE f(RH), small ammonium sulfate (Pitchford et al. 2007), on 35% of the dry extinction. A stirred layer holds one mixing ratio of water, so its humidity climbs to its top. That makes the denser band under the clean air without a parameter for it.
4. **The column is kept.** Every hour has the preset's AOD to 1e-4, so orbit keeps its air.
5. The density table gets 62.5 m nodes below 8 km (256 nodes, was 128 at 1 km). The aerial transmittance march is exact for any node layout.
6. The state is rounded (20 m, 1% humidity), so a running clock rebuilds the tables in steps.

**Assumed, not measured:** the 35% swelling share, half of the sources at the ground, a 5 day lifetime, a layer edge of a tenth of its depth, at least 120 m of night layer. The first three set how strong dawn haze is.

Phase function and absorption stay OPAC's: `scout-skylight` compared the measured NEON_ONAQ summer aerosol with it at equal AOD and found sky luminance within 0.3% and colour within 2%.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| All haze in the shallow layer at dawn | The day's haze does not sink at night. It would need a source that natural air lacks |
| Slow horizontal cells of haze | Not built. Needs measured variation at 5 to 20 km before it earns a cost per pixel |
| Shadows of ridges and clouds in the haze | `goldenhour` has them (`shafts.slang`) |
| A static deeper profile (`air-distance`) | Simpler, right for the afternoon, has no hour or season |

## Consequences

Visible range depends on hour and month at the same column. Climate values are Salt Lake's everywhere, as the ground altitude of the model already is. The monthly column of `season-spring` (`seasonal_aod550`) multiplies with this.

## How we would know we were wrong

Ground extinction outside the IMPROVE range for the same column (test `ground_haze_as_measured`), a column that changes with the hour (`every_hour_keeps_the_column`), or blind verdicts for the static profile.

## Sources

- NASA POWER hourly API (MERRA-2): PBLTOP, PS, T2M, RH2M.
- IMPROVE f(RH) table: <https://vista.cira.colostate.edu/Improve/the-improve-algorithm>, `fRHRevisedIMPROVE.csv`.
- IMPROVE against AERONET NEON_ONAQ: `air-distance`, note of 2026-12-25.
