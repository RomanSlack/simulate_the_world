# ADR 0108: One continuous evening, from the last sun to starlight

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** atmosphere, lighting-gi, camera-optics (exposure sign), apps/stw (light set-up, exposure, surface resolve)
**Implements:** the sunset part of [ADR 0040](0040-sun-by-height.md)

## Context

The sun set for the whole frame at the camera's nadir, so grass stayed orange after the valley floor had lost the sun while the crests showed only a trace of last light. Past sunset the meter put every scene at the same grey and the white balance removed the blue, so the blue hour looked like an overcast noon. The exposure then changed by steps where the meter left out dark pixels and where the camera ran out of shutter. Below sun -7 deg the sky was too dark and too blue against measurements.

## Decision

1. **The sun sets by height.** `stw_atmosphere::sunset_by_height` gives the sun at 16 heights: refraction, the horizon dip and the visible share of the disc. `light.sun_vis` carries the share, the resolve the colour. From 0.5 deg up it equals the daytime table.
2. **The key body is the one that lights the frame.** Shadow maps follow the Sun until the Moon takes over at sun -6 deg. The Moon counts from 3 deg below its own horizon, so the sunset table brings its beam in from zero.
3. **Finished shades are relit per channel.** Grass and leaves hand over a colour and the sun's share of it. The resolve now splits that share by channel, so blades in shadow lose the beam's orange and not only its brightness.
4. **The twilight sky is computed, not fitted.** The scattering table samples 16 x 16 directions crowded at the horizon (swarm `scout-skylight`); 8 x 8 uniform ones missed the bright band there and left deep twilight up to 4 times too dark. The table is stored 8192 times larger, because at sun -11 deg its values were 2 to 4 steps of a half float and the sky turned violet.
5. **Sky rays are split where they leave Earth's shadow**, with four times the steps towards the Sun, in twilight only. A step across that edge drew a hard arc over the sunset.
6. **One exposure program from day to starlight.** The shutter may stay open 15 s, dark pixels are dropped from the meter only where black space can be in view (blended in stops from 40 to 120 km at night), and the target grey eases down by 1.5 EV between 100 and 0.1 cd/m^2. Once the Sun has set the exposure also keeps the brightest tenth of the frame at white or below, so the afterglow keeps its colour.
7. **Automatic white balance stops at 7000 K on the blue side**, as cameras do, so the blue hour stays blue. It also stays near the daylight line (red gain times blue gain 0.97 or more), because a red sun or moon low in a blue sky otherwise turned the haze green.
8. **Sensor noise is that of a 24 megapixel photo shown at the frame's size.**

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Fit the twilight to the measured zenith (Patat et al. 2006) with a gain per channel, on the Sun's light or on the scattering factor | Both were built and measured. The first reddened the sunset glow and turned the evening teal. The second matched the brightness to 25%, but it hid the sampling error, and its colour was wrong: a spectrum drawn straight between the V and R bands misses ozone's absorption near 600 nm. |
| Eye observer at night by default | The eye's twilight look is not tuned yet, and the switch is itself a jump. The eye mode stays available. |
| Spherical multiple scattering solved offline (libRadtran, 4D table) | The next step for the remaining error of decision 4. `scout-skylight` has a spectral Monte Carlo reference to measure it against. |

## Consequences

- Decision 4 against measurement (`examples/twilight_table`, clean air): illuminance on level ground is 1.3 to 1.9 times the USNO curve (Janiczek and DeYoung 1987) from sun -5 to -12 deg, where it was 1.5 times to 0.27 times. The remaining colour error of the overhead sky is open (`scout-skylight`).
- Decision 6 follows the auto-key fit of Krawczyk et al. 2005 against its value at 1000 cd/m^2 (0.7 stops at 10 cd/m^2, 2 at 1), weighted from sun 3 deg to -1 deg, so shade by day keeps the plain meter. Stopping at 1.5 EV is a choice.
- A 15 s shutter does not smear moving things: the engine does not simulate long-exposure motion.
