---
id: celestial-0003
layer: celestial
title: Moon position to 1 arcsec (truncated ELP/MPP02 or DE440 segments)
status: claimed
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
