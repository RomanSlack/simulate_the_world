---
id: atmosphere-0008
layer: atmosphere
title: Ground albedo per surface in multiple scattering (water is 0.06, not 0.3)
status: claimed
owner: claude-agent-sky4
branch: atmosphere/0008-0009-albedo-twilight
claimed_at: 2026-12-11
depends: [atmosphere-0004, ocean-0006]
metric: ocean/toa_radiance_err
---

## Goal

ocean-0006 found the atmosphere's multiple-scattering LUT assumes ground albedo 0.3 everywhere (`AtmosphereParams::ground_albedo`), making the sky over water 21% (440 nm) to 46% (680 nm) too bright off glint; `ocean.toa_radiance_err` is 32.4% (target 10%) as shipped and 6.7% at albedo 0.06. Make the ground term follow the surface: for example, store the multiscatter LUT at albedo 0 plus an albedo-proportional term, and evaluate with a local or regional mean albedo. This changes the atmosphere contract: write an ADR (next free number), status Proposed.

## Acceptance

- `ocean.toa_radiance_err` mean at most 10% off glint and 15% in glint (lead decision 2026-12-11: gate on the mean; report p95, do not gate it).
- Land skies unchanged within atmosphere's existing sky RMSE tolerance.
- Atmosphere stays within its 0.5 ms budget.

## Notes

Lead decisions recorded with this task (from ocean-0006 / water-lakes-0004 review):
- Maritime aerosol over the sea is the more correct assumption than continental clean; track as a follow-up once this lands. libRadtran gives aerosol single-scattering albedo 0.947 at sea level, the atmosphere README quotes 0.97: check which is used.
- Great Salt Lake natural June is the grazed clear-water state; score against clear-year June scenes; weight each year equally; the lake metric is band-averaged over Landsat band responses, not single wavelengths (water-lakes README wording to fix in the next water-lakes task).
