---
id: ocean-0006
layer: ocean
title: "OSOAA top-of-atmosphere reference over the sea (glint and water-leaving radiance through the atmosphere)"
status: claimed
owner: claude-agent-waterref
branch: water/refs-gsl-osoaa
claimed_at: 2026-12-11
depends: [ocean-0001, atmosphere-0002]
metric: ocean.toa_radiance_err
---

## Goal

Produce the end-to-end physics reference: TOA radiance over the ocean computed by OSOAA (Chami et al. 2015; GPL, run offline only, never linked), with the atmosphere layer's reference profile and aerosol, a Cox-Munk surface and Case-1 water.

## Acceptance criteria

- OSOAA runs at 440, 550, 680 nm and 380 to 780 nm in 10 nm steps; sun zenith 10, 30, 60 deg; W = 2, 7, 12 m/s; chlorophyll 0.1 and 1 mg/m^3; view zenith 0 to 70 deg every 5 deg, relative azimuth 0 to 180 deg every 15 deg.
- Tables under 10 MB in `bench/refs/public/ocean/` with the generating script, the OSOAA version and all inputs.
- Setup check: OSOAA surface-only glint vs the analytic Cox-Munk value within 2% at three geometries.
- Scoring script for `ocean.toa_radiance_err` (spec targets: <= 10% off glint, <= 15% in glint). CPU only. No em-dashes.
