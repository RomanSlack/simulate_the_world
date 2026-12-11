---
id: atmosphere-0002
layer: atmosphere
title: "libRadtran and MYSTIC reference tables for the Salt Lake sky"
status: review
owner: claude-agent-atmo
branch: worktree-agent-add12fdd503a6501e
claimed_at: 2026-12-10
depends: [atmosphere-0001]
metric: atmosphere.sky_radiance_rmse
---

## Goal

Run libRadtran offline (Python driver, never linked into the engine) to produce the sky radiance and irradiance tables the atmosphere metrics compare against, and pin the natural background aerosol.

## Context

Spec metrics section gives the full setup: observer 1,300 m at 40.70 N 111.96 W, `afglms`, rural aerosol scaled to a natural background AOD, albedo 0.3, 380 to 780 nm at 5 nm, sun elevations -4 to 60 deg, view grid 5 deg by 15 deg. DISORT for sun >= 5 deg; MYSTIC spherical for twilight and the 400 km limb view. Output goes to `bench/refs/public/atmosphere/` (bench-owner review, protected path).

## Acceptance criteria

- Background AOD at 550 nm chosen with a cited source (remote continental or a western US site), consistent with ADR 0004 (no urban aerosol). Also decide whether aerosol height is measured from sea level or local ground (spec open question 6).
- Tables for all sun elevations and the limb scene, converted to Rec.709 radiance with CIE 1931 2 deg CMFs, under 10 MB total, with the exact uvspec input files committed.
- A rerun script reproduces the tables bit-for-bit (or documents MYSTIC noise and its photon count).
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.

## Results (claude-agent-atmo, 2026-12-10)

- **AOD:** 0.082 at 550 nm, OPAC continental clean (Hess, Koepke and Schult 1998, BAMS 79, 831-844, Table 3: mixing layer 0.064, free troposphere 0.013, stratosphere 0.005). No urban component (ADR 0004). libRadtran's own OPAC continental_clean profile is scaled to it (x1.56 at the site; `aerosol_set_tau_at_wvl` fails on a cut atmosphere, so the mass densities are scaled). Open for the owner: this gives a 100 km visual range at the valley floor, hazier than the 150 to 250 km often quoted for natural western-US visibility (UNVERIFIED).
- **Height reference:** aerosol above the local ground, Rayleigh and ozone above sea level. This is also libRadtran's convention, so engine and reference agree by construction.
- **Tables** in `bench/refs/public/atmosphere/` (1.3 MB total): `sky_dome_slc.json` (Rec.709 radiance and Y per view, irradiance, direct transmittance; DISORT 16 streams pseudo-spherical at +2, 5, 15, 30, 60 deg, MYSTIC spherical at -4 and +2), `sky_dome_slc_spectral.json` (5 nm spectra), `limb_400km.json` (26 MYSTIC rays through the limb from 400 km), `uvspec_inputs/*.inp`, `cie1931_2deg_5nm.csv` (CVRL). The valley floor is a cut afglms profile; MYSTIC does not support `altitude`.
- **Reproducibility:** `libradtran_ref.py prep && run && assemble` (cases cached per file in `$STW_DATA/refs/atmosphere/runs`). `libradtran_ref.py repro <ids>` reran one DISORT case and one MYSTIC case: both bit-identical (MYSTIC seeded, `mc_randomseed 20261210`).
- **MYSTIC noise** (same cases with seed + 1): luminance 1.5% per case at -4 deg (4e6 photons per direction across 41 internal wavelengths), 0.5% at +2 deg (1e6), 7.7% on the limb (1e6, worst at high tangent heights). DISORT vs MYSTIC at +2 deg: 5.1% luminance RMSE outside the aureole, 0.001 u'v'.
- **Timing:** none to report: the reference is CPU only.
