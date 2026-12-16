---
id: time-slider-0005
layer: time-slider
title: The Moon as the light at night, plus a starlight and airglow floor
status: review
owner: claude-agent-tod1
branch: time-slider/0005-moonlight
claimed_at: 2026-12-12
depends: [time-slider-0002]
metric: night ground illuminance at the owner pose vs sourced values
---

## Goal

At night the Moon lights the world (atmosphere, sky light, clouds, water, direct light and shadows) with its phase and its slightly red spectrum, and a moonless night keeps a neutral 0.002 lx floor.

## Done (apps/stw only)

- `engine.rs`: the light is the Moon once its light on the ground beats the twilight sky (engine-measured twilight table, 2x hysteresis, decided every 30 frames); it uses celestial's interim Moon photometry (`moon_irradiance_interim`, Allen 2000 phase law, B-V 0.92). `lighting.sun` already took the Moon as key body after sunset, so shadows agree. `--no-moonlight` for A/B.
- Night floor 0.002 lx (Schlyter, via Wikipedia "Lux") on the ground light and in the white balance.

## Measured (L40S, owner pose, green x 683)

| Case | Engine | Sourced |
|---|---|---|
| Full Moon high (2026-10-26 07:30) | about 0.25 lx | 0.05 to 0.3 lx (Kyba, Mohar and Posch 2017, A&G) |
| 64% Moon 38 deg up | about 0.031 lx | about 0.03 (Allen phase law, by hand) |
| Moonless clear | 0.002 lx (floor) | 0.002 lx (Schlyter) |
| Handover at sun -10 to -12 deg | 0.031 -> 0.032 lx | continuous |

## Open

- The sky dome has no airglow or zodiacal light yet: the night-sky brightness metric (about 21.6 to 22 mag/arcsec^2 V at a dark zenith) needs a celestial or atmosphere change (cross-layer).
- Twilight and moonlight do not add: below the handover only the Moon lights the sky.
- The disc itself: celestial-0006 (maps, ROLO check) is unchanged.
