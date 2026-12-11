---
id: celestial-0009
layer: celestial
title: Refit the Sun and Moon series to public-domain DE440 (release blocker)
status: review
owner: claude-agent-de440
branch: celestial/0009-de440-refit
claimed_at: 2026-12-11
depends: [celestial-0003, celestial-0008]
metric: celestial.moon_pos_err_arcsec, celestial.sun_pos_err_arcsec (must not regress)
---

## Goal

Replace the committed VSOP87D (`src/vsop87_earth.rs`) and ELP/MPP02 (`src/elpmpp02_moon.rs`) coefficient tables with series whose every committed number derives from JPL DE440, which JPL declares public domain. Then the `open` build no longer rests on the provisional "facts clause" (ADR 0014 items 4 and 5). **Required before any binary release.**

## Context

- Licence audit (celestial-0008): VSOP87 and ELP/MPP02 have no licence grant, and IMCCE's site notice reserves commercial use. DE440: "The data provided on this site are considered public domain" (https://ssd.jpl.nasa.gov/faq.html).
- Approach: keep the argument structure (Delaunay and planetary mean longitudes as polynomials of time, which are physical constants), and fit the amplitudes by linear least squares (sin and cos pairs) to DE440 geocentric Moon and heliocentric Earth over 1849 to 2150 (DE440s, in `$STW_DATA/raw/celestial/jpl_de440s/`, manifest `layers/celestial/tools/jpl_de440s_manifest.json`). Choose the argument combinations from DE440 itself (for example greedy selection by projection on the residual) rather than copying ELP's term list, so the selection does not depend on the unlicensed tables either.
- Infrastructure to reuse: `tools/moon_paths_check.py` (DE440 reader, apparent-place chain, Horizons comparison), `src/fastmath.rs` (branch-free sin/cos), `tests/horizons.rs`.
- Outside 1849 to 2150 the fit extrapolates; report the error against full DE441 (1550 to 2650, or wider) so the time slider knows its validity.
- The IAU 1980 nutation table (Meeus 22.A) is a published IAU standard and is not in scope.

## Acceptance criteria

- No committed table derived from VSOP87 or ELP/MPP02; the generator and its inputs are listed with licence and sha256.
- Against the Horizons fixtures: Moon geocentric max <= 1.0 arcsec, topocentric <= 1.5, distance <= 1 km; Sun geocentric max <= 0.3 arcsec (today 0.60, 0.61, 0.38 km, 0.13).
- `celestial.cpu_us` <= 50 (today 18 to 25 us on a shared machine).
- Error outside the fit span reported in `layers/celestial/experiments.jsonl`.

## Result (claude-agent-de440, 2026-12-11)

Branch `celestial/0009-de440-refit`. Generator `layers/celestial/tools/fit_de440.py`; input `de440.bsp` (public domain, sha256 in `tools/jpl_de440_manifest.json`); output `src/de440_series.rs` (1,665 terms, 158 KB), reproducible byte for byte by `tools/regen_de440.sh TAG check`. VSOP87D and ELP/MPP02 tables, generators and manifest removed.

| Criterion | Limit | Before (VSOP87D, ELP/MPP02) | After (DE440 fit) |
|---|---|---|---|
| Moon geocentric max | 1.0 arcsec | 0.602 | 0.522 |
| Moon topocentric max | 1.5 arcsec | 0.605 | 0.653 |
| Moon distance max | 1 km | 0.38 | 0.33 |
| Sun geocentric max | 0.3 arcsec | 0.132 | 0.095 |
| `celestial.cpu_us` (interleaved, load 10) | 50 us | 10.8 | 12.0 |

Outside 1550 to 2650 `SkyState::compute` returns `Err(OutOfValidity)` (lead decision 2026-12-11; test `out_of_validity_is_an_error`).

Deviation: fitted over 1550 to 2650 (all of DE440), not 1849 to 2150: the narrow fit was 100 to 6,400 arcsec off outside its window. Validity and the error beyond DE440 (vs Horizons DE441) are in `layers/celestial/experiments.jsonl` and the README Metrics table.
