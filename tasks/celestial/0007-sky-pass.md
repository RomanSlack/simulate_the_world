---
id: celestial-0007
layer: celestial
title: GPU pass celestial.sky (discs, stars, Milky Way, refraction) in the frame graph
status: claimed
owner: claude-agent-celestial3
branch: celestial/0007-sky-pass
claimed_at: 2026-12-11
depends: [celestial-0004, celestial-0005, render-core-0003, atmosphere-0003, core-coords-0006]
metric: pass.celestial
---

## Goal

Register `celestial.update` (uniforms) and `celestial.sky` with `render-core`; draw top-of-atmosphere radiance of the Sun and Moon discs, planets, stars and the Milky Way into sky pixels of `color.hdr`, before `atmosphere.composite` attenuates them. Switch the crate's `Tt` to `core_coords::SimTime`.

## Context

Spec Outputs (compositing order, which needs the matching line in the atmosphere spec), Budgets (0.08 ms, proposed from frame headroom), and open question 5 (refracted direction). Skip the star draw when the brightest star times `pre_exposure` is under 10^-4 of display white.

## Acceptance criteria

- Bench scene `bench/scenes/celestial/night-sky-twin-peaks` (2026-01-18 06:00 UTC: Moon at -69 deg elevation and 0.5% lit per Horizons, Sun below -18 deg).
- `pass.celestial` p99 <= 0.08 ms there and on `dive-orbit-to-grass`, timed through `tools/gpu-lock` with the power state recorded.
- `celestial.star_photometry_err` <= 0.05 mag RMS and `celestial.star_astrometry_err_px` <= 0.1 px at a 1 deg field of view.
- Rendered Sun disc integral equals `sun_irradiance_toa` within 0.5% (catches double limb darkening and pre-exposure mistakes).
- Contact sheet in the gallery: noon, sunset, full-Moon night, moonless night, B0 orbit.
