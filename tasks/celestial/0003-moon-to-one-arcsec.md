---
id: celestial-0003
layer: celestial
title: Moon position to 1 arcsec (truncated ELP/MPP02 or DE440 segments)
status: review
owner: claude-agent-moon
branch: celestial/0003-0008-moon
claimed_at: 2026-12-11
depends: [celestial-0002]
metric: celestial.moon_pos_err_arcsec
---

## Goal

Cut the Moon's error vs Horizons from 9.8 arcsec (Meeus ch. 47) to <= 1 arcsec, keeping `SkyState::compute` <= 50 us.

## Context

Low priority: 10 arcsec is invisible except through a telephoto (3.3 arcsec per pixel at a 1 deg field of view). Two candidate paths; measure both before choosing:
1. ELP/MPP02 (Chapront and Francou 2003, A&A 404, 735) truncated by amplitude with a generator script like `layers/celestial/tools/gen_vsop87.py` (pure function of time, no data dependency).
2. DE440 Chebyshev segments ingested by the data pipeline (DE440s is about 32 MB for 1849 to 2150; licence check needed).

## Acceptance criteria

- `celestial.moon_pos_err_arcsec` max <= 1.0 over the existing 501-instant fixture; topocentric Moon <= 1.5 arcsec at Twin Peaks.
- Distance error <= 1 km (now 46.8 km).
- Cost per call reported; `celestial.cpu_us` <= 50.
- Truncation threshold and its error vs the full series recorded in `layers/celestial/experiments.jsonl`.

## Result (claude-agent-moon, 2026-12-11)

- Moon geocentric vs Horizons: **max 0.602 arcsec, RMS 0.174** over the 501 instants (criterion <= 1.0; was 9.82). **Pass.**
- Topocentric Moon at Twin Peaks: **max 0.605 arcsec, RMS 0.313** (criterion <= 1.5). **Pass.**
- Distance: **max 0.38 km** (criterion <= 1 km). **Pass**, measured against Horizons' light-time range: Horizons' `delta` is |Moon_bary(t - tau) - Earth_bary(t)|, which differs from the geocentric distance by up to 38 km (DE440s reproduces `delta` to 0.004 km). Most of the old "46.8 km" was this definition difference, not Meeus error.
- Cost: `SkyState::compute` **18.5 to 25 us** (best of 200 batches of 20, release, machine shared at load average 55 to 78), of which the Moon series 10.7 to 11.6 us; main measured 26 to 30 us with the same probe, so the frame got cheaper. Criterion `celestial.cpu_us` <= 50. **Pass.** Paid for by evaluating VSOP87D once with analytic rates (the Earth velocity used to take two more evaluations) and a branch-free sin/cos.
- Truncation threshold and error vs the full series: 8 sweep points in `layers/celestial/experiments.jsonl`; shipped 0.02 arcsec / 0.02 km = 849 of 35,901 terms, max 0.73 arcsec and 0.50 km over 1900 to 2100 (2.2 arcsec, 1.06 km over 1000 to 3000). **Pass.**
- Both paths measured: full ELP/MPP02 0.105 arcsec, DE440s 0.098 arcsec (ERFA pnm06a chain; 0.12 with IAU 1980 nutation like ours). DE440 not chosen: 6 MB per 200 years of runtime data and a fixed 1849 to 2150 span; it is the licence-clean fallback (ADR 0014 item 5).
- Open: the ELP/MPP02 coefficients have no licence grant (see celestial-0008). The generated table is committed on the same "facts" basis as VSOP87D, accepted provisionally by the lead; `celestial-0009` removes the dependency before any binary release.
