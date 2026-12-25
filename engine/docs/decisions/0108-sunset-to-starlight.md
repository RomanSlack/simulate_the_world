# ADR 0108: One continuous evening, from the last sun to starlight

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** celestial, atmosphere, lighting-gi, camera-optics (exposure sign), apps/stw (light set-up, exposure, surface resolve)
**Implements:** the sunset part of [ADR 0040](0040-sun-by-height.md)

## Context

The sun set for the whole frame at the camera's nadir, so grass stayed orange after the valley floor had lost the sun while the crests showed only a trace of last light. Past sunset the meter put every scene at the same grey and the white balance removed the blue, so the blue hour looked like an overcast noon. The exposure then changed by steps where the meter left out dark pixels and where the camera ran out of shutter. Below sun -7 deg the sky was too dark and too blue against measurements.

## Decision

1. **The sun sets by height.** `stw_atmosphere::sunset_by_height` gives the sun at 16 heights: refraction, the horizon dip and the visible share of the disc. `light.sun_vis` carries the share, the resolve the colour. From 0.5 deg up it equals the daytime table.
2. **The key body is the one that lights the frame.** Shadow maps follow the Sun until the Moon takes over at -6 deg.
3. **Finished shades are relit per channel.** Grass and leaves hand over a colour and the sun's share of it. The resolve now splits that share by channel, so blades in shadow lose the beam's orange and not only its brightness.
4. **Twilight is calibrated to measurements.** `stw_celestial::sun::twilight_gain` multiplies the Sun's light for the scattered sky below -3 deg, per channel, from the zenith brightness in U B V R I at Paranal (Patat et al. 2006) and the USNO illuminance curve (Janiczek and DeYoung 1987).
5. **One exposure program from day to starlight.** The shutter may stay open 15 s, dark pixels are dropped from the meter only where black space can be in view, and the target grey eases down by 1.5 EV between 100 and 0.1 cd/m^2.
6. **Automatic white balance stops at 7000 K on the blue side**, as cameras do, so the blue hour stays blue.
7. **Sensor noise is that of a 24 megapixel photo shown at the frame's size.**

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Eye observer at night by default | The eye's twilight look is not tuned yet, and the switch is itself a jump. The eye mode stays available. |
| Higher multiple-scattering table resolution | A 4x finer table moved the twilight values by at most a third at -7 deg and by little elsewhere. The missing light is in the closure. |
| Spherical multiple scattering solved offline (libRadtran, 4D table) | The right long-term fix. It would replace decision 4. Measure it against `examples/twilight_table`. |

## Consequences

- Decision 4 is a correction, not a model: it scales the sky towards and away from the sunset alike. The zenith and horizontal measurements it is built on disagree by up to 1.6x.
- The 1.5 EV of decision 5 is a choice. The auto-key fit of Krawczyk et al. 2005 falls by 2 stops from 1000 to 1 cd/m^2.
- A 15 s shutter does not smear moving things: the engine does not simulate long-exposure motion.
