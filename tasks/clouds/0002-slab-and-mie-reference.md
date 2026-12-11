---
id: clouds-0002
layer: clouds
title: "libRadtran slab-cloud reference tables and Mie phase tables"
status: claimed
owner: claude-agent-cloudref
branch:
claimed_at: 2026-12-10
depends: [clouds-0001]
metric: clouds.slab_reflectance_err (provides the reference)
---

## Goal

Produce the physics reference for `clouds.slab_reflectance_err`: reflectance and transmittance of horizontally infinite, homogeneous water-cloud slabs. Also produce the Mie phase tables that the engine and Mitsuba use.

## Context

See the spec's Metrics section. `atmosphere-0002` already sets up libRadtran (GPL, run offline only, never linked); reuse its install. CPU only, no GPU.

## Acceptance criteria

- **libRadtran runs** (uvspec, DISORT 32 streams, `wc_properties mie`):
  - droplet r_eff 10 um, plus 8.5 and 11.8 um;
  - slab 1 km thick, between 2 and 3 km altitude;
  - optical depth 1, 4, 16, 64 at 550 nm;
  - sun zenith 0 and 60 deg;
  - outputs: radiance at nadir and at 60 deg view (reflected and transmitted), plus flux reflectance and transmittance;
  - wavelengths 680, 550, 440 nm, and 380 to 780 nm in 10 nm steps;
  - pure-cloud cases with no atmosphere above or below (Rayleigh off), plus one case with the `atmosphere` reference atmosphere on.
- **Tables** committed under `bench/refs/public/clouds/` (under 5 MB), with the generating script and a README stating the libRadtran version and inputs.
- **Phase tables:** Mie phase functions (0 to 180 deg, 0.1 deg steps near the forward peak) for the three radii, and the fitted Jendersie and d'Eon parameters for each, with the fit error.
- **Cross-check:** one case (tau 16, sun 0 deg) agrees within 2% with an independent CPU Monte Carlo slab integrator.
- No em-dashes.
