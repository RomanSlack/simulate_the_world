# ADR 0301: Clean summer haze is stirred through 3 km, not 1 to 2

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `atmosphere` (preset `natural_present_slc_clean_summer`, version 6), `apps/stw --stand` (all aerial perspective of the Valley View)

## Context

ADR 0021 set the haze column to a measured clean summer value, AOD 0.050, and kept OPAC's vertical profile, which holds the
haze in the lowest 1 to 2 km. That puts 19.6 1/Mm of aerosol extinction at the valley floor. On June and July days with the same
column, seven IMPROVE sites between 1,215 and 2,481 m have site medians of 8.8 to 12.6, with no fall by height
(docs/research/air/air-distance.md). A forested range 20 km away had 1.1 to 1.2 times too little contrast, one 80 km away 1.7 to 2.2 times.

## Decision

`AtmosphereParams::with_stirred_haze()` moves the same column into a layer stirred to 3 km above the floor (one node of transition,
free air above unchanged). The clean summer preset uses it, and `--aod` keeps it under `--stand`. 3 km is the whole kilometre that meets the
stations: 10.7 1/Mm at the floor (2 km gives 13.4, 4 km 9.1). The Dive's default preset stays OPAC, because its libRadtran
tables are made with that profile. `tests/distance.rs` holds any later profile to the measurements.

## Alternatives considered

| Option | Why not |
|---|---|
| Lower the AOD instead | The column is measured; the sky overhead and the view from orbit would be wrong |
| Haze as a layer with a day and a season (ADR 0184, haze-b2) | More complete; may replace this if it passes the same tests |
| Leave it | The old floor value is that of Lone Peak, beside the city, not of natural air |

## Consequences

- Transmittance at 550 nm to a range 29 km away goes from 0.45 to 0.56; Mount Olympus from the valley stand 0.79 to 0.84.
- Photos from the valley hold city haze near the ground and may look hazier than the engine.
- No GPU cost: the same table, other numbers.

## How we would know we were wrong

A transmissometer or nephelometer in the eastern Great Basin on a day with AOD near 0.05 that reads above 13 1/Mm of aerosol
extinction, or lidar profiles that end the summer afternoon haze below 2 km.
