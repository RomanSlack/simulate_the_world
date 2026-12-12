---
id: lighting-gi-0015
layer: lighting-gi
title: Per-pixel sunset by the lit point's height (replace the app's global sun-fade window)
status: open
owner:
branch:
claimed_at:
depends: [time-slider-0001]
metric: twilight ground illuminance at the owner pose vs measured (sun -0.4 to -6 deg), and alpenglow on the Wasatch crest (sun -1 to -2.3 deg)
---

## Goal

Direct sun on each lit point ends when the sun sets **for that point**, not for the camera's nadir. A point at height h above the sea-level horizon sees the sun's upper limb until about `-(0.83 + acos(R / (R + h)))` deg geometric (0.57 deg refraction, 0.27 deg radius, the horizon dip): about -0.8 deg on the valley floor (1.3 km MSL above a 1.3 km valley horizon counts as about 0), about -2.3 deg on the Wasatch crest 2 km above it. Terrain in between is already handled by `lighting.sun` horizon occlusion.

## Context

- `apps/stw/src/engine.rs` `SUN_FADE_DEG` fades direct sun for the whole frame by the geometric sun elevation at the camera's nadir, and lifts the sun to at least the window's top so the transmittance LUT is non-zero. time-slider-0001 (gallery 1430, 1437) moved it from (-6, 2) to (-2, 0.5) deg as a stopgap.
- Measured at the owner pose (40.701214, -111.858794, eye 2 m; green-channel horizontal irradiance x 683, an approximate lux), before -> after the stopgap: sun -0.4 deg 5,550 -> 1,300 lx; -2.0 deg 3,330 -> 271; -3.6 deg 1,420 -> 70; -5.1 deg 230 -> 14. Commonly quoted clear-sky values (not yet verified against a primary source): about 400 lx at sunset, 3.4 lx at the end of civil twilight (-6 deg).
- The stopgap still leaves partial sun on the valley floor between -0.8 and -2 deg, and fading at -1.1 instead (tested) kills the crest's alpenglow at -0.4 deg. A per-pixel test fixes both.

## Acceptance criteria

- Sun visibility per pixel includes the planet's horizon at the point's height (the dip), with the transmittance along the actual grazing path (not a lifted sun).
- Owner-pose twilight series (sun -0.4, -1, -2, -3.6 deg) shows the crest lit and the floor dark between -0.8 and -2.3 deg; floor illuminance within 2x of the measured series; `layers/atmosphere/tools/orbit_shots_check.py` passes; `SUN_FADE_DEG` removed from `apps/stw`.
- Within the lighting.sun budget.

## Notes

- Reproduce with `layers/time-slider/tools/twilight_ab.sh OUT TAG` through `tools/remote` (owner-pose stills with `--stats`, plus the orbit check).
