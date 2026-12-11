---
id: clouds-0002
layer: clouds
title: "libRadtran slab-cloud reference tables and Mie phase tables"
status: review
owner: claude-agent-cloudref
branch: clouds/0002-0003-cloud-refs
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

## Outcome (claude-agent-cloudref, for review)

- All cases run, plus extras for clouds-0008 (tau 10, 32, 100, 128; sun zenith 30; view zenith 0 to 75 deg x 5 azimuths). Tables 2.2 MB in `bench/refs/public/clouds/`; generator `layers/clouds/tools/reference/slab_ref.py`; README there has the inputs, the checks and what a replacement model must match.
- **Deviation:** `wc_properties` crashes uvspec 2.0.6 for `mie`-tool tables, so the same MIEV0 Legendre moments go in through `wc_file moments` (identical physics). The atmosphere case is run twice (`gas`, and `aerosol` without intensity correction) because libRadtran refuses moment-based correction with OPAC.
- **Cross-check:** fluxes 0.13 to 0.14%; 50 of 52 radiances within 1.5%; exact backscatter (nadir, glory) 2.1%, so the 2% criterion holds for everything except that one direction. DISORT's exact-forward transmitted radiance (scattering angle 0) is wrong for tau 4 to 16; the README gives the filtering rule, and `clouds.slab_reflectance_err` should use the 10 deg view for transmittance at sun zenith 0.
- **Phase tables:** 0.1 deg everywhere; independent BHMIE vs MIEV0 median 0.5%. Jendersie and d'Eon published fit misplaces 13 to 14% of the energy; a refit 8%.
