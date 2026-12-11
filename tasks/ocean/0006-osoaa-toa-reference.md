---
id: ocean-0006
layer: ocean
title: "OSOAA top-of-atmosphere reference over the sea (glint and water-leaving radiance through the atmosphere)"
status: review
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

## Results (2026-12-11, claude-agent-waterref)

- OSOAA runs: **met.** 738 runs of OSOAA V2.0 (commit 8e4914f) cover 380 to 780 nm every 10 nm (440, 550, 680 included), sun 10 / 30 / 60, W 2 / 7 / 12, chl 0.1 / 1, view zenith 0 to 70 every 5 deg, relative azimuth 0 to 180 every 15 deg.
- Tables: **met.** `bench/refs/public/ocean/osoaa_toa.json` (2.65 MB, TOA and just above the surface, every input per wavelength), generator `layers/ocean/tools/osoaa_ref.py`, derived input files by sha256 in `osoaa_inputs.manifest.json`.
- Setup check: **met.** Surface-only OSOAA vs analytic Cox-Munk: +0.19, +0.32, +0.11, +0.59, +0.03% at 5 geometries (`osoaa_glint_check.json`).
- Scorer: **met.** `layers/ocean/tools/score_toa.py` (mean absolute relative error per glint class, p95 and bias reported). First measurement with the CPU composition `ocean-toa`: as shipped 32.4% off glint, 21.3% in glint (**FAIL**, the atmosphere's multiple-scattering LUT assumes ground albedo 0.3); with ground albedo 0.06: 6.7% (p95 14.4%) and 4.2% (p95 9.3%) (**PASS on the mean**).
- Details: layers/ocean/README.md, section "OSOAA top-of-atmosphere reference (ocean-0006)"; attempts in layers/ocean/experiments.jsonl.
