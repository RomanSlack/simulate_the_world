---
id: celestial-0002
layer: celestial
title: Sun and Moon ephemeris crate (stw-celestial), validated against JPL Horizons
status: review
owner: claude-agent-celestial
branch: worktree-agent-aae0777bb668b0f28
claimed_at: 2026-12-10
depends: [celestial-0001]
metric: celestial.sun_pos_err_arcsec
---

## Goal

Pure-Rust Sun and Moon positions as a function of time and observer: apparent geocentric RA/Dec of date, ECEF positions, topocentric azimuth/elevation, angular radii, lunar phase.

## Context

Spec: [layers/celestial/README.md](../../layers/celestial/README.md) (Outputs, Metrics). Methods: truncated VSOP87D (Sun), Meeus ch. 47 (Moon), IAU 1980 nutation, IAU 2006 obliquity and GMST. Time is a local `Tt(i64)` with the same representation as `core-coords`' `SimTime` (core-coords-0006).

## Acceptance criteria

- `celestial.sun_pos_err_arcsec` <= 1.0 over 501 instants 1950 to 2050 vs Horizons DE441. Result: max 0.132, RMS 0.075.
- `celestial.moon_pos_err_arcsec` <= 10. Result: max 9.82, RMS 2.97.
- Twin Peaks azimuth/elevation (435 samples per body, measured UT1): Sun <= 1 (0.44), Moon <= 10 (5.13).
- `SkyState::compute` <= 50 us per call. Result: 19.5 us (release, desktop busy).
- cargo build, test, clippy -D warnings pass. Fixtures under 200 KB (125 KB).

## Notes

Done on the branch above (created with celestial-0001). Switch `Tt` to `SimTime` when core-coords-0006 merges (folded into celestial-0007).
