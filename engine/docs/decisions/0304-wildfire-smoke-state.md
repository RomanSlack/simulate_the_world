# ADR 0304: Wildfire smoke is a state of the air by date

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** atmosphere (`AtmosphereParams::extra`, `smoke`), apps/stw (one line per frame, `--smoke`)

## Context

Smoke from far fires is an ordinary part of a northern Utah summer: 1 to 46 days between July and September, median 8, with
optical depths (AOD at 550 nm) of 0.15 to 1.1 against 0.05 in the engine's clear air. On a day of 0.6 the beam loses a
third, sky light triples and the far slopes disappear. Measurements and sources: `docs/research/air/air-smoke.md`.
Before this, the engine could only thicken its clear air (`--aod`), whose particles, colour and height are not smoke's.

## Decision

1. **One extra aerosol slot, shared with dust (ADR 0302).** `AtmosphereParams::extra: Option<ExtraAerosol>`: optical depth,
   Angstrom exponent, albedo and phase function per channel, and the layer it is mixed in. `aerosol()` folds it on the
   CPU with the clear air into one effective aerosol. Everything that reads the air (sun, sky tables, aerial view, light by altitude,
   the tables' change hash) reads that sum, so nothing can change alone. No new texture, pass or shader sample.
   `None` and an optical depth of 0 give the same bits as before.
2. **Smoke's values are measured** at AERONET NEON_ONAQ: albedo 0.939/0.942/0.947, asymmetry 0.608/0.633/0.671 with the
   retrieved phase function as a table, Angstrom 1.66. It is mixed evenly to 2.8 km above the valley floor.
3. **By date.** Ten measured seasons give their own days, linear from noon to noon. Any other year repeats one of the ten,
   chosen and moved by up to a week with an integer hash of the year, so the spread between years stays real. The optical
   depth moves in steps of 0.002, so the lookup tables rebuild every few minutes of world time, not every frame.
4. **By place.** The model's air is one sphere around the camera, so smoke ends with distance from the Interior West (full to
   700 km, gone at 1,500 km) and with height (full to 20 km, gone at 200 km).
5. **A wider forward cut in smoke** (`Aerosol::peak_deg`): the light that scatters again leaves scattering below 35 degrees in the beam (10 in
   clear air), approached by the share of the smoke in the scattering. With 10 degrees the sky light under smoke of 0.95 is 17 to
   34% below libRadtran, with 35 within 4% over 12 cases (sun 20 to 60 degrees up). One angle fits all three channels. The shader reads it from `band_mie.w`.
   These numbers predate the sky train's finer multiple scattering table (S6). On that table 35 degrees gives -3 to +6% for sky light and
   up to 1.4% for the beam over all 16 cases (test run on the merged tree); the other angles were not rerun.
6. `--smoke auto|A` in the app; `--aod` turns the automatic smoke off, because it states the whole aerosol. The larger of smoke and
   dust takes the slot.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Second aerosol with its own density and phase in the shaders | A fourth density, a second phase fetch and in-scatter block in every pass, paid in clear air too. Worth it for a plume above clean air |
| Scale the clear aerosol (`with_aod550`) | Wrong colour (Angstrom 1.21), asymmetry and height; the light on the ground would not match |
| A screen-space tint or fog | Sun, sky and ground would not agree |
| A random smoke day by month | Loses the episodes and the difference between 2019 and 2021 |

## Consequences

- The mix of clear air and smoke does not change with height. Above the layer the engine still sees the mean albedo and phase
  function. Clear air is 5 to 25% of the total, and its own phase function is similar.
- The layer has no horizontal structure: no plume edge, no smoke pooled in one canyon, no layer aloft over clean air.
- From orbit there is no smoke; it fades in between 200 and 20 km.
- `p.mie_*` are the clear air alone. Read sums through `p.aerosol()`.
- In the pictures the sky away from the sun is grey-blue (blue/green 1.20 at AOD 0.95), not the white-orange of the brief. The mean colour of the sky
  light agrees with libRadtran within 6% per channel at 20 to 60 degrees sun height. By direction, and at a low sun, it is unchecked:
  `print_sky` in `tests/extra_aerosol.rs` prints the engine's side.

## How we would know we were wrong

`tests/extra_aerosol.rs` holds beam and sky light to libRadtran for 16 cases. libRadtran with the same optics matches the measured
broadband light in Salt Lake City within the spread of the hours. A lidar or ceilometer record that puts most smoke above the
mixed layer would call for point 4 of the table's first row, the layer aloft.
