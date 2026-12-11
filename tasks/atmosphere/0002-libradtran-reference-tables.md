---
id: atmosphere-0002
layer: atmosphere
title: "libRadtran and MYSTIC reference tables for the Salt Lake sky"
status: claimed
owner: claude-agent-atmo
branch:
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
