# ADR 0021: Natural Present aerosol: clean continental summer, AOD 0.050 at 550 nm

**Status:** Proposed
**Date:** 2026-12-11
**Affects:** `atmosphere` (presets, reference tables), `apps/stw` (which preset it loads), `bench` (atmosphere physics gates and their libRadtran tables), every layer that reads the sky (`lighting-gi`, `clouds`, `water-lakes`, `camera-optics` via exposure)

## Context

The owner directed (2026-12-11) that the Valley View sky must not be hazy and must carry no human pollution: the Natural Present (ADR 0004) has no humans, so its aerosol is natural dust and biogenic only.

The engine's Natural Present aerosol (atmosphere-0002) is OPAC "continental clean" at its published global column AOD of 0.082 at 550 nm (Hess, Koepke and Schult 1998, BAMS 79, Table 3). Measured alternatives near the standpoint (atmosphere-0013, `$STW_DATA/refs/valley-view/`):

| Source | AOD 550 nm | Angstrom 440-870 |
|---|---|---|
| AERONET NEON_ONAQ (40.18 N 112.45 W, 1,656 m, remote Great Basin, no city), level 2.0 daily means, June and July, 597 days | p10 0.034, p25 0.049, p50 0.068, p75 0.098, p90 0.139 | p25 0.98, p50 1.22, p75 1.48 |
| MERRA-2 via NASA POWER, Salt Lake cell, 2012-06-25 20:30 and 21:30 UTC (the Valley View hour, includes urban and probably fire smoke) | 0.14, 0.13 | about 0.9 |
| OPAC continental clean (today's preset) | 0.082 | 1.1 to 1.4 |

The upper half of ONAQ's summer distribution is wildfire smoke and dust episodes (for example 0.24 to 0.28 on 2017-08-04 to 06). The lower quartile is the measured state of the Great Basin's air on clean summer days, with the same Angstrom exponent as OPAC continental clean, so the aerosol type (and its phase function, size distribution and single-scattering albedo) can stay and only its amount changes.

What it changes at the Valley View (2012-06-25 21:00 UTC, sun 64.4 deg; libRadtran DISORT, `tools/valley/valley_ref.py`): visible diffuse fraction 0.123 to 0.096; aerial transmittance at 550 nm to Lone Peak (21 km) 0.43 to see the experiments log for the engine's values after the change.

## Decision

1. Add the preset `AtmosphereParams::natural_present_slc_clean_summer()`: OPAC continental clean scaled to AOD 0.050 at 550 nm (`CLEAN_SUMMER_AOD550`, the ONAQ June-July lower quartile 0.049 rounded), preset version 4. Same profile, phase function, single-scattering albedo.
2. The Valley View profile (`apps/stw --stand`) uses it now (atmosphere-0013).
3. **Proposed for a human:** make it the Natural Present default for the whole engine (The Dive). That needs the committed libRadtran tables (`bench/refs/public/atmosphere/sky_dome_slc*.json`, AOD 0.082) regenerated at 0.050 with `tools/reference/libradtran_ref.py` (AOD550 constant) and the physics gates re-run, plus `orbit_shots_check.py` on the live app. Until then the Dive keeps 0.082.
4. Seasonal and event aerosol (winter, smoke, dust storms) stays `weather`'s job (atmosphere README open question 1); this ADR fixes only the clean baseline.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep 0.082 (OPAC global continental clean) | It is a global mean including continental pollution-influenced sites; at the ONAQ 60th percentile it reads hazier than the clean days the owner wants |
| The day's MERRA-2 value 0.135 | Includes today's urban aerosol and probable smoke; the owner excluded human pollution |
| A pre-industrial model value (AeroCom PI) | Model-dependent and coarse (about 2 deg); a measured remote-site distribution 75 km away is more direct. Worth a cross-check |
| ONAQ p10 (0.034) | Rarely reached; the lower quartile is "clean" without being an extreme |
| ONAQ's measured phase function instead of OPAC's | Measured summer ONAQ almucantar phase is 1.2 to 1.4x OPAC at 60 to 180 deg and 1.5x at 1.7 deg; a separate change with its own reference run (libRadtran explicit phase moments) |

## Consequences

- Clearer air: deeper blue sky, less veil on the ranges, a smaller diffuse share (less fill in shadows).
- Reference photos for haze must be from equally clean days: atmosphere-0013 screens them against the same ONAQ record (keep days with AOD at most about 0.06) and still notes that valley photos contain urban boundary-layer aerosol that ONAQ does not see.
- Bench tables and gates must be regenerated before point 3.

## How we would know we were wrong

Clean-day photos of the Wasatch from the valley floor (ONAQ AOD at most 0.05) show distant ridges clearly hazier, or skies paler near the horizon, than the engine at 0.050 under the same camera model; or IMPROVE natural-conditions visibility estimates for the Great Basin imply a ground extinction well above the preset's.
